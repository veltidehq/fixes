//! Tests of the HTTP routes without a database.

use super::*;
use axum::body::{Body, to_bytes};
use axum::http::header::COOKIE;
use std::time::Instant;
use tokio::net::TcpListener;
use tower::ServiceExt;

mod answers;
mod contract;
mod github;
mod metrics;
mod model;
mod project_people;
mod projects;
mod role_check;

const FIXES: &str = "https://fixes.example";
const ME: &str = "/api/v1/people/me";

fn access(pool: PgPool, is_set_up: bool) -> Access {
    let settings = access::Settings::read(|name| {
        let value = match name {
            "FIXES_URL" => FIXES,
            "FIXES_OIDC_ISSUER" => "https://accounts.example",
            "FIXES_OIDC_CLIENT_ID" => "fixes-of-the-company",
            "FIXES_OIDC_CLIENT_SECRET" => "the-client-secret",
            _ => "ada@example.com",
        };
        (is_set_up || name == "FIXES_URL").then(|| value.to_owned())
    });
    Access::new(pool, settings.unwrap()).unwrap()
}

/// The operations of all modules with an encryption key that only tests have.
fn all_operations(pool: &PgPool) -> Router<Access> {
    let github = Github::of_a_test(pool.clone());
    let projects = Projects::new(pool.clone(), github.clone());
    operations(Agent::of_a_test(pool.clone()), github, projects)
}

/// A web folder of its own for each test, and a database at `port` of this machine.
async fn send(test: &str, port: u16, is_set_up: bool, request: Request) -> Response {
    send_counted(test, port, is_set_up, request, &Counts::default()).await
}

/// The same as `send`, for a test that reads the counts after it.
async fn send_counted(
    test: &str,
    port: u16,
    is_set_up: bool,
    request: Request,
    counts: &Counts,
) -> Response {
    let web = std::env::temp_dir().join(format!("fixes-httpapi-{}-{test}", std::process::id()));
    std::fs::create_dir_all(web.join("_app")).unwrap();
    std::fs::write(web.join("index.html"), "<h1>Fixes</h1>").unwrap();
    std::fs::write(web.join("_app/start.js"), "start()").unwrap();

    let url = format!("postgres://fixes:hidden@127.0.0.1:{port}/fixes");
    let pool = PgPool::connect_lazy(&url).unwrap();
    let access = access(pool.clone(), is_set_up);
    let operations = all_operations(&pool);
    let router = router(pool, access, operations, &web, counts.clone());
    let response = router.oneshot(request).await.unwrap();
    std::fs::remove_dir_all(web).unwrap();
    response
}

async fn respond(test: &str, port: u16, path: &str) -> Response {
    let request = Request::get(path).body(Body::empty()).unwrap();
    send(test, port, true, request).await
}

async fn read(response: Response) -> (StatusCode, String) {
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

async fn ask(test: &str, port: u16, path: &str) -> (StatusCode, String) {
    read(respond(test, port, path).await).await
}

/// The status and the code of an answer that has the error shape.
async fn refusal(response: Response) -> (u16, String) {
    let (status, body) = read(response).await;
    let body: Value = serde_json::from_str(&body).unwrap();
    assert!(body["error"]["message"].is_string(), "{body}");
    assert_eq!(body["error"]["details"], json!({}), "{body}");
    let code = body["error"]["code"].as_str().unwrap().to_owned();
    (status.as_u16(), code)
}

fn api_request(method: Method, path: &str, origins: &[&str], cookie: Option<&str>) -> Request {
    let mut request = Request::builder().method(method).uri(path);
    for origin in origins {
        request = request.header(ORIGIN, *origin);
    }
    if let Some(cookie) = cookie {
        request = request.header(COOKIE, cookie);
    }
    request.body(Body::empty()).unwrap()
}

fn assert_not_ready((status, body): (StatusCode, String)) {
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["error"]["code"], "not_ready");
    assert_eq!(body["error"]["message"], "The database does not answer.");
    assert_eq!(
        body["error"]["details"],
        json!({}),
        "the cause is for the log"
    );
}

#[tokio::test]
async fn healthz_answers_without_the_database() {
    let (status, _) = ask("healthz", 1, "/healthz").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn readyz_refuses_when_the_database_is_down() {
    assert_not_ready(ask("down", 1, "/readyz").await);
}

#[tokio::test]
async fn readyz_refuses_in_time_when_the_database_is_silent() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let start = Instant::now();
    assert_not_ready(ask("silent", silent.local_addr().unwrap().port(), "/readyz").await);
    assert!(start.elapsed() < Duration::from_secs(3));
}

/// The clock of this test jumps to the next limit when nothing else can happen.
#[tokio::test(start_paused = true)]
async fn a_session_check_ends_in_time_when_the_database_is_silent() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = silent.local_addr().unwrap().port();
    let start = tokio::time::Instant::now();
    let request = api_request(Method::GET, ME, &[], Some("__Host-fixes-session=a-secret"));
    assert_not_ready(read(send("silent-session", port, true, request).await).await);
    // The question for the data can need the same time after this one, and the page waits 5 s.
    assert!(start.elapsed() < Duration::from_millis(2400));
}

#[tokio::test]
async fn root_and_client_routes_give_the_web_interface() {
    for (test, path) in [("root", "/"), ("client-route", "/projects/x")] {
        let (status, body) = ask(test, 1, path).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "<h1>Fixes</h1>"));
    }
}

#[tokio::test]
async fn the_browser_checks_the_page_each_time() {
    for (test, path) in [("cache-root", "/"), ("cache-route", "/projects/x")] {
        assert_eq!(
            respond(test, 1, path).await.headers()[CACHE_CONTROL],
            "no-cache"
        );
    }
}

#[tokio::test]
async fn a_missing_asset_is_not_the_web_interface() {
    let (status, body) = ask("asset", 1, "/_app/start.js").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "start()"));
    let (status, body) = ask("old-asset", 1, "/_app/old.js").await;
    assert_eq!((status, body.as_str()), (StatusCode::NOT_FOUND, ""));
}

#[tokio::test]
async fn only_the_own_origin_can_change_something() {
    let current = "/api/v1/sessions/current";
    let wrong: [&[&str]; 8] = [
        &[],
        &["null"],
        &["https://evil.example"],
        &["http://fixes.example"],
        &["https://fixes.example.evil.example"],
        &["https://fixes.example:8443"],
        &[FIXES, "https://evil.example"],
        &["https://evil.example", FIXES],
    ];
    let changes = [
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
        // Each method that is not a read needs the own origin, also one that nobody uses.
        Method::from_bytes(b"PURGE").unwrap(),
    ];
    for origins in wrong {
        for method in &changes {
            for path in [current, "/api/v1/unknown", "/api"] {
                let request = api_request(method.clone(), path, origins, None);
                let refused = refusal(send("origin", 1, true, request).await).await;
                let expected = (403, "wrong_origin".to_owned());
                assert_eq!(refused, expected, "{method} {path} {origins:?}");
            }
        }
    }
    let own = api_request(Method::DELETE, current, &[FIXES], None);
    let refused = refusal(send("own-origin", 1, true, own).await).await;
    assert_eq!(refused, (401, "signed_out".to_owned()));
    let read = api_request(Method::GET, ME, &["https://evil.example"], None);
    let refused = refusal(send("read-origin", 1, true, read).await).await;
    assert_eq!(refused, (401, "signed_out".to_owned()));
    // An answer to HEAD has no body.
    let head = api_request(Method::HEAD, ME, &["https://evil.example"], None);
    let answer = send("head-origin", 1, true, head).await;
    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_api_checks_in_a_fixed_order() {
    let cookie = Some("__Host-fixes-session=a-secret");
    for is_set_up in [false, true] {
        for path in [
            "/api",
            "/api/",
            "/api/v1",
            "/api/v1/",
            "/api/v1/unknown",
            "/api/v2/people",
        ] {
            let request = api_request(Method::GET, path, &[], cookie);
            let refused = refusal(send("unknown", 1, is_set_up, request).await).await;
            assert_eq!(refused, (404, "not_found".to_owned()), "{path}");
        }
        // A read never signs out, because another site can start a read.
        for (method, path) in [
            (Method::POST, ME),
            (Method::GET, "/api/v1/sessions/current"),
        ] {
            let wrong_method = api_request(method, path, &[FIXES], cookie);
            let refused = refusal(send("method", 1, is_set_up, wrong_method).await).await;
            assert_eq!(refused, (405, "method_not_allowed".to_owned()), "{path}");
        }
    }
    for (is_set_up, cookie, expected) in [
        (false, cookie, (503, "sign_in_not_set_up")),
        (false, None, (503, "sign_in_not_set_up")),
        (true, None, (401, "signed_out")),
        (true, Some("__Host-other=a-secret"), (401, "signed_out")),
        (
            true,
            Some("__host-fixes-session=a-secret"),
            (401, "signed_out"),
        ),
        (true, cookie, (503, "not_ready")),
    ] {
        let request = api_request(Method::GET, ME, &[], cookie);
        let response = send("order", 1, is_set_up, request).await;
        assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
        let (status, code) = refusal(response).await;
        assert_eq!((status, code.as_str()), expected);
    }
}

#[tokio::test]
async fn a_later_operation_is_closed_too() {
    let sessions: [(Sessions, _); 3] = [
        (require_sessions, (401, "signed_out")),
        (role_check::as_admin, (404, "not_found")),
        (role_check::without_a_role, (404, "not_found")),
    ];
    for (sessions, (status, code)) in sessions {
        let pool = PgPool::connect_lazy("postgres://fixes@127.0.0.1:1/fixes").unwrap();
        let later = all_operations(&pool).route("/later", get(async || "data"));
        let request = api_request(Method::GET, "/api/v1/later", &[], None);
        let router = api(later, access(pool, true), sessions);
        let refused = refusal(router.oneshot(request).await.unwrap()).await;
        assert_eq!(refused, (status, code.to_owned()));
    }
}

#[tokio::test]
async fn sign_in_without_its_settings_goes_home() {
    for path in ["/sign-in", "/sign-in/callback?code=a-code&state=a-state"] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let answer = send("not-set-up", 1, false, request).await;
        assert_eq!(answer.status(), StatusCode::SEE_OTHER);
        assert_eq!(answer.headers()["location"], "/");
    }
}

/// This version of Fixes has no receiver for the events of GitHub.
#[tokio::test]
async fn the_address_for_webhooks_takes_no_event() {
    let event = Request::post("/webhooks/github").body(Body::from("{}"));
    let answer = send("webhook", 1, true, event.unwrap()).await;
    assert_eq!(answer.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn each_answer_has_the_protection_headers() {
    let paths = [
        "/",
        "/projects/x",
        "/_app/start.js",
        "/_app/old.js",
        "/healthz",
        "/readyz",
        ME,
        "/api",
        "/sign-in/callback",
    ];
    for path in paths {
        let answer = respond("headers", 1, path).await;
        for (name, value) in [
            ("content-security-policy", "frame-ancestors 'none'"),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "same-origin"),
        ] {
            assert_eq!(answer.headers()[name], value, "{path}");
        }
    }
}
