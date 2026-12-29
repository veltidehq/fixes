//! The role check with a session that needs no database.

use axum::extract::Extension;
use axum::http::header::{CONTENT_TYPE, COOKIE as COOKIE_HEADER};

use super::super::roles::{LowestRole, Rule};
use super::contract::{PERSON, openapi, operations as declared, path_of};
use super::github;
use super::model::{self, CODE, KEY, SETTINGS, TESTS, good_body, model_change};
use super::project_people;
use super::projects;
use super::*;
use crate::access::{Log, Session, log_everything};

/// The same operation with the two answers that a role can have for a person below it.
static PLANTED: [Rule; 2] = [
    Rule {
        method: Method::GET,
        path: "/api/v1/hidden/{id}",
        lowest_role: LowestRole::Admin {
            below: Error::NotFound,
        },
    },
    Rule {
        method: Method::GET,
        path: "/api/v1/open",
        lowest_role: LowestRole::None,
    },
];

pub fn as_admin(v1: Router<Access>, _: &Access) -> Router<Access> {
    v1.route_layer(Extension(Session::of_a_person(true)))
}

pub fn without_a_role(v1: Router<Access>, _: &Access) -> Router<Access> {
    v1.route_layer(Extension(Session::of_a_person(false)))
}

/// The real API with the session of `sessions`, and a database at `port` of this machine.
pub async fn call(sessions: Sessions, port: u16, request: Request) -> Response {
    let url = format!("postgres://fixes@127.0.0.1:{port}/fixes");
    let pool = PgPool::connect_lazy(&url).unwrap();
    let operations = all_operations(&pool);
    let router = api(operations, access(pool, true), sessions);
    router.oneshot(request).await.unwrap()
}

pub fn json_request(method: Method, path: &str, content_type: Option<&str>, body: Body) -> Request {
    let mut request = api_request(method, path, &[FIXES], None);
    if let Some(content_type) = content_type {
        let content_type = HeaderValue::from_str(content_type).unwrap();
        request.headers_mut().insert(CONTENT_TYPE, content_type);
    }
    *request.body_mut() = body;
    request
}

fn change(body: impl Into<Body>) -> Request {
    let path = format!("/api/v1/people/{PERSON}");
    json_request(Method::PATCH, &path, Some("application/json"), body.into())
}

/// A cursor that Fixes can read, in base64url: 17 bytes for the people, and the 24 of `Cursor::write` for the entries.
pub fn good_cursor(template: &str) -> String {
    match template {
        "/api/v1/people" | project_people::LIST => format!("AQ{}", "A".repeat(21)),
        "/api/v1/audit-entries" => "A".repeat(32),
        // 16 bytes of an ID, and the name "Billing".
        "/api/v1/projects" => format!("{}EJpbGxpbmc", "A".repeat(21)),
        _ => panic!("no cursor for {template}"),
    }
}

/// The clock of this test jumps to the next limit, because each question to the database waits for one.
#[tokio::test(start_paused = true)]
async fn a_call_below_the_role_gets_the_declared_refusal() {
    for operation in declared() {
        let path = path_of(&operation.path);
        let method = Method::from_bytes(operation.method.as_bytes()).unwrap();
        let request = |method: &Method| {
            let body = Body::from(good_body(&path));
            json_request(method.clone(), &path, Some("application/json"), body)
        };
        let name = format!("{method} {path}");
        let below = call(without_a_role, 1, request(&method)).await;
        if let Some((status, code)) = operation.below {
            assert_eq!(refusal(below).await, (status, code.to_owned()), "{name}");
            if method == Method::GET {
                let (head, body) =
                    read(call(without_a_role, 1, request(&Method::HEAD)).await).await;
                assert_eq!((head.as_u16(), &*body), (status, ""), "HEAD {path}");
            }
        } else {
            assert!(![403, 404].contains(&below.status().as_u16()), "{name}");
        }
        for method in [&method, &Method::HEAD] {
            if method == Method::HEAD && operation.method != "GET" {
                continue;
            }
            let of_admin = call(as_admin, 1, request(method)).await.status();
            assert!(
                [200, 503].contains(&of_admin.as_u16()),
                "{name}: {of_admin}"
            );
        }
    }
}

/// The operations of `PLANTED`, and one at the address of another one that has no row.
fn planted(sessions: Sessions) -> Router {
    let pool = PgPool::connect_lazy("postgres://fixes@127.0.0.1:1/fixes").unwrap();
    let access = access(pool.clone(), true);
    let v1 = all_operations(&pool)
        .route("/hidden/{id}", get(async || "data"))
        .route("/open", get(async || "data").post(async || "data"));
    let v1 = sessions(check_roles(v1, &PLANTED), &access);
    Router::new().nest("/api/v1", v1).with_state(access)
}

#[tokio::test]
async fn a_rule_is_only_for_its_own_method() {
    for sessions in [as_admin as Sessions, without_a_role] {
        let request = api_request(Method::POST, "/api/v1/open", &[], None);
        let answer = planted(sessions).oneshot(request).await.unwrap();
        assert_eq!(refusal(answer).await, (404, "not_found".to_owned()));
    }
}

#[tokio::test]
async fn a_rule_can_hide_an_operation_from_a_person_below_the_role() {
    for (sessions, path, expected) in [
        (
            without_a_role as Sessions,
            "/api/v1/hidden/x",
            Some("not_found"),
        ),
        (as_admin, "/api/v1/hidden/x", None),
        (without_a_role, "/api/v1/open", None),
        // An operation without a row.
        (as_admin, "/api/v1/people/me", Some("not_found")),
    ] {
        for method in [Method::GET, Method::HEAD] {
            let request = api_request(method.clone(), path, &[], None);
            let answer = planted(sessions).oneshot(request).await.unwrap();
            if method == Method::HEAD {
                let status = if expected.is_some() { 404 } else { 200 };
                assert_eq!(answer.status(), status, "HEAD {path}");
            } else if let Some(code) = expected {
                assert_eq!(refusal(answer).await, (404, code.to_owned()), "{path}");
            } else {
                assert_eq!(read(answer).await, (StatusCode::OK, "data".to_owned()));
            }
        }
    }
}

#[tokio::test]
async fn an_input_that_fixes_cannot_read_is_refused_only_after_the_role() {
    let good = r#"{"is_admin": true}"#;
    let path = format!("/api/v1/people/{PERSON}");
    let with_type = |content_type| json_request(Method::PATCH, &path, content_type, good.into());
    let list = |query: &str| {
        let path = format!("/api/v1/people?{query}");
        api_request(Method::GET, &path, &[], None)
    };
    let nobody = |body: &'static str| {
        let path = "/api/v1/people/not-a-uuid";
        json_request(Method::PATCH, path, Some("application/json"), body.into())
    };
    let cursor = format!("cursor={}", good_cursor("/api/v1/people"));
    let twice = format!("{cursor}&{cursor}");
    let log = Log::default();
    let _guard = log_everything(&log);
    tracing::trace!("a line of this test");
    let requests = || {
        let mut requests = vec![with_type(None), with_type(Some("text/plain"))];
        // 3 MB is more than Fixes reads, although the text is good JSON.
        requests.push(change(" ".repeat(3 * 1024 * 1024) + good));
        requests.push(change(vec![0xff, 0xfe]));
        requests.extend(
            [
                "",
                "{}",
                "true",
                "[true]",
                r#""is_admin""#,
                r#"{"is_admin": 1}"#,
                r#"{"is_admin": null}"#,
                r#"{"is_admin": true, "is_admin": false}"#,
                r#"{"is_admin": true, "name": "Mallory"}"#,
                r#"{"is_admin": true} {}"#,
            ]
            .map(change),
        );
        requests.extend(["cursor=", "cursor=x", &twice].map(list));
        requests.push(nobody("{"));
        for path in ["/api/v1/audit-entries", "/api/v1/audit-entries/export"] {
            for query in [
                "from=",
                "until=2020-03-10",
                "action=x",
                "limit=5",
                "cursor=x",
            ] {
                let path = format!("{path}?{query}");
                requests.push(api_request(Method::GET, &path, &[], None));
            }
        }
        // The file has no pages, so it refuses also a cursor that the list can read.
        let cursor = good_cursor("/api/v1/audit-entries");
        let export = format!("/api/v1/audit-entries/export?cursor={cursor}");
        requests.push(api_request(Method::GET, &export, &[], None));
        requests.extend(model::unreadable());
        requests.extend(github::unreadable());
        requests.extend(projects::unreadable_of_the_install());
        requests
    };
    for (number, request) in requests().into_iter().enumerate() {
        let refused = refusal(call(as_admin, 1, request).await).await;
        assert_eq!(refused, (400, "invalid_request".to_owned()), "{number}");
    }
    let text = log.text();
    assert!(
        text.contains("a line of this test"),
        "the log has each level"
    );
    assert!(!text.contains(KEY), "a refusal writes the key to the log");
    assert!(!text.contains(CODE), "a refusal writes the code to the log");
    for (number, request) in requests().into_iter().enumerate() {
        let refused = refusal(call(without_a_role, 1, request).await).await;
        assert_eq!(refused, (403, "forbidden".to_owned()), "{number}");
    }
}

/// A good cursor passes, so the sample with two of them is refused only because of the second one.
#[tokio::test(start_paused = true)]
async fn one_good_cursor_goes_on_to_the_database() {
    let path = format!("/api/v1/people?cursor={}", good_cursor("/api/v1/people"));
    let request = api_request(Method::GET, &path, &[], None);
    assert_not_ready(read(call(as_admin, 1, request).await).await);
}

/// The input of the contract is good, so the request goes on to the database, which is away.
#[tokio::test(start_paused = true)]
async fn fixes_reads_the_role_change_that_the_contract_describes() {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let operation = &contract["paths"]["/api/v1/people/{person_id}"]["patch"];
    let body = &operation["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(body["$ref"], "#/components/schemas/RoleChange");
    let schema = &contract["components"]["schemas"]["RoleChange"];
    let mut body = json!({});
    for (name, field) in schema["properties"].as_object().unwrap() {
        assert_eq!(field["type"], "boolean", "{name}");
        body[name] = json!(true);
    }
    assert_eq!(schema["required"], json!(["is_admin"]));
    assert_not_ready(read(call(as_admin, 1, change(body.to_string())).await).await);
}

/// Each parameter of the contract has a good value, so the request goes on to the database, which is away.
#[tokio::test(start_paused = true)]
async fn fixes_reads_each_query_parameter_that_the_contract_declares() {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let mut checked = 0;
    for (path, item) in contract["paths"].as_object().unwrap() {
        let parameters = item["get"]["parameters"].as_array();
        for declared in parameters.into_iter().flatten() {
            let shared = declared["$ref"].as_str();
            let shared = shared.and_then(|address| contract.pointer(address.strip_prefix('#')?));
            let parameter = shared.unwrap_or(declared);
            let name = parameter["name"].as_str().unwrap();
            // `path_of` has a value for each name in an address.
            if parameter["in"] == "path" {
                assert!(path.contains(&format!("{{{name}}}")), "{path} {name}");
                continue;
            }
            assert_eq!(parameter["in"], "query", "{path} {name}");
            let schema = &parameter["schema"];
            let value = match (schema["type"].as_str(), schema["format"].as_str()) {
                (Some("string"), Some("uuid")) => PERSON.to_owned(),
                (Some("string"), Some("date-time")) => "2020-03-10T12:00:00Z".to_owned(),
                (Some("string"), None) if name == "cursor" => good_cursor(path),
                (Some("string"), None) if name == "search" => "ada".to_owned(),
                (Some("array"), None) => {
                    assert_eq!(parameter["explode"], false, "{path} {name}");
                    let actions = "#/components/schemas/AuditAction";
                    assert_eq!(schema["items"]["$ref"], actions, "{path} {name}");
                    openapi::audit_actions(openapi::FILE).unwrap().join(",")
                }
                _ => panic!("no value for {path} {name}"),
            };
            let address = format!("{}?{name}={value}", path_of(path));
            let request = api_request(Method::GET, &address, &[], None);
            let (status, body) = read(call(as_admin, 1, request).await).await;
            assert_eq!(status, 503, "{path} {name}: {body}");
            checked += 1;
        }
    }
    // Two lists of people have a cursor each, and the one of the install has a search and a Project too.
    assert!(checked >= 16, "{checked}");
}

/// The clock of this test jumps to the next limit when nothing else can happen.
#[tokio::test(start_paused = true)]
async fn a_database_that_is_silent_after_the_session_check_ends_a_request_in_time() {
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = silent.local_addr().unwrap().port();
    let good = r#"{"is_admin": true}"#;
    let list = api_request(Method::GET, "/api/v1/people", &[], None);
    // Only after the second check of the role does Fixes say that this is nobody.
    let nobody = "/api/v1/people/not-a-uuid";
    let nobody = json_request(Method::PATCH, nobody, Some("application/json"), good.into());
    let without_key = r#"{"address": "http://127.0.0.1:1/v1", "model": "m"}"#;
    let settings = api_request(Method::GET, SETTINGS, &[], None);
    let save = model_change(SETTINGS, good_body(SETTINGS));
    let test = model_change(TESTS, without_key);
    let of_others = [list, change(good), nobody, settings, save, test];
    for request in of_others
        .into_iter()
        .chain(github::readable())
        .chain(projects::readable())
        .chain(project_people::readable())
    {
        let start = tokio::time::Instant::now();
        assert_not_ready(read(call(as_admin, port, request).await).await);
        // The session check can need the same time before, and the page waits 5 s.
        assert!(start.elapsed() < Duration::from_millis(2400));
    }
    let log = Log::default();
    let _guard = log_everything(&log);
    // The page waits 5 s for the entries and 15 s for the file, which can need more time than one page of the list.
    for (path, least, limit) in [("", 0, 2400), ("/export", 2400, 10_400)] {
        let path = format!("/api/v1/audit-entries{path}");
        let request = api_request(Method::GET, &path, &[], None);
        let start = tokio::time::Instant::now();
        assert_not_ready(read(call(as_admin, port, request).await).await);
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(least), "{path}");
        assert!(waited < Duration::from_millis(limit), "{path}");
    }
    // The operator sees the cause of each of the two.
    let causes = log.text().matches("server: no answer in time").count();
    assert_eq!(causes, 2, "{}", log.text());
}

/// Each operation at each level: no client secret, no cookie and no person is in the log.
// NOTE: the persons of the record come only from PostgreSQL, so only the `container_` tests can find them in the log.
#[tokio::test(start_paused = true)]
async fn no_operation_writes_a_secret_or_a_person_to_the_log() {
    const COOKIE: &str = "a-session-secret-that-no-log-may-have";
    let log = Log::default();
    let _guard = log_everything(&log);
    let cookie = format!("__Host-fixes-session={COOKIE}");
    let closed = declared().into_iter().filter(|one| one.below.is_some());
    let closed: Vec<_> = closed.collect();
    assert!(closed.len() >= 8);
    for operation in closed {
        let path = path_of(&operation.path);
        let method = Method::from_bytes(operation.method.as_bytes()).unwrap();
        for sessions in [as_admin as Sessions, without_a_role] {
            let mut request = change(good_body(&path));
            *request.method_mut() = method.clone();
            *request.uri_mut() = path.parse().unwrap();
            let cookie = HeaderValue::from_str(&cookie).unwrap();
            request.headers_mut().insert(COOKIE_HEADER, cookie);
            call(sessions, 1, request).await;
        }
    }
    // GitHub sends the browser to this page with the code in its address.
    let page = format!("/settings/github/registered?code={CODE}&state=a-state");
    assert_eq!(respond("return-page", 1, &page).await.status(), 200);
    let text = log.text();
    // The changes of the Admin came to the database, which is away.
    assert!(text.contains("a request to the API failed"), "{text}");
    // The message gives only the position, because CodeQL refuses a secret in the output of a test too.
    let secrets = [
        "the-client-secret",
        COOKIE,
        KEY,
        CODE,
        // The encryption key of `Agent::of_a_test`.
        &"A".repeat(43),
        "Ada Lovelace",
        "ada@example.com",
    ];
    for (position, secret) in secrets.into_iter().enumerate() {
        assert!(!text.contains(secret), "the log has secret {position}");
    }
}

#[tokio::test]
async fn an_admin_sees_the_sign_in_settings_without_the_secret() {
    let request = api_request(Method::GET, "/api/v1/sign-in-settings", &[], None);
    let answer = call(as_admin, 1, request).await;
    assert_eq!(answer.headers()[CACHE_CONTROL], "no-store");
    let (status, body) = read(answer).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_str(&body).unwrap();
    let expected = json!({
        "issuer": "https://accounts.example",
        "client_id": "fixes-of-the-company",
        "redirect_url": format!("{FIXES}/sign-in/callback"),
        "first_admin": "ada@example.com",
    });
    assert_eq!(body, expected);
}
