//! Each failure of GitHub has its reason after one request, and no text of GitHub goes out.

use tokio::net::TcpListener;

use super::*;

const TEXT: &str = "internal-text-of-github";

#[tokio::test]
async fn each_status_of_github_has_its_reason_after_one_request() {
    let key = private_key();
    let none = ("x-none", "0");
    for (status, (name, value), reason) in [
        (300, none, Reason::Redirect),
        (302, ("location", "/api/v3/other"), Reason::Redirect),
        (399, none, Reason::Redirect),
        (400, none, Reason::RequestRefused),
        (401, none, Reason::KeyRefused),
        (403, none, Reason::RequestRefused),
        (403, ("x-ratelimit-remaining", "10"), Reason::RequestRefused),
        (403, ("x-ratelimit-remaining", "0"), Reason::TooManyRequests),
        (403, ("retry-after", "60"), Reason::TooManyRequests),
        (404, none, Reason::NotFound),
        (422, none, Reason::RequestRefused),
        (429, none, Reason::TooManyRequests),
        (499, none, Reason::RequestRefused),
        (500, none, Reason::GithubFailed),
        (503, ("retry-after", "0"), Reason::GithubFailed),
        (599, none, Reason::GithubFailed),
        (600, none, Reason::AnswerNotReadable),
    ] {
        let github =
            GitHub::start(move |_| Reply::Text(status, name, value, TEXT.to_owned())).await;
        let expected = failed(reason, Some(status));
        assert_eq!(
            test_at(&github.address, &key).await,
            expected,
            "{status} {name}"
        );
        let received = github.received();
        assert_eq!(received.len(), 1, "no repeat after {status}");
        assert_eq!(received[0].operation, "GET /api/v3/app");
        for (name, value) in [
            ("user-agent", "fixes"),
            ("accept", "application/vnd.github+json"),
            ("x-github-api-version", "2022-11-28"),
        ] {
            let sent: Vec<_> = received[0].headers.get_all(name).iter().collect();
            assert_eq!(sent, [value], "{name}");
        }
    }
}

#[tokio::test]
async fn an_answer_that_fixes_cannot_read_is_named() {
    let key = private_key();
    let large = json!({"padding": "x".repeat(ANSWER_BYTES)}).to_string();
    for (case, body) in [
        ("a page", format!("<html>{TEXT}</html>")),
        ("half an object", "{\"id\": 4101".to_owned()),
        ("a list", "[]".to_owned()),
        ("no body", String::new()),
        ("no rights", json!({"id": 1, "name": "x"}).to_string()),
        ("more than 5 MB", large),
    ] {
        let reply = body.clone();
        let github = GitHub::start(move |_| Reply::Text(200, "x-none", "0", reply.clone())).await;
        let expected = failed(Reason::AnswerNotReadable, Some(200));
        assert_eq!(test_at(&github.address, &key).await, expected, "{case}");
    }
}

#[tokio::test]
async fn an_app_that_lost_a_right_is_named() {
    let app = |request: &Received| {
        assert_eq!(request.operation, "GET /api/v3/app");
        let mut rights = rights();
        rights["issues"] = json!("read");
        Reply::Json(
            200,
            json!({
                "id": 1, "name": "x", "html_url": "x", "owner": {"login": "x"}, "permissions": rights,
            }),
        )
    };
    let github = GitHub::start(app).await;
    let expected = failed(Reason::PermissionsMissing, Some(200));
    assert_eq!(test_at(&github.address, &private_key()).await, expected);
}

/// After a new right of the App, each account must accept it. Until then, its tokens do not have it.
#[tokio::test]
async fn an_account_that_did_not_accept_each_right_is_named() {
    let github = GitHub::start(|request| {
        let mut accepted = rights();
        accepted["issues"] = json!("read");
        Reply::Json(200, match &*request.operation {
            "GET /api/v3/app" => json!({
                "id": 1, "name": "x", "html_url": "x", "owner": {"login": "x"}, "permissions": rights(),
            }),
            "GET /api/v3/app/installations" => json!([
                {"id": 7, "account": {"login": "acme"}, "permissions": accepted, "suspended_at": null},
            ]),
            other => panic!("{other}"),
        })
    })
    .await;
    let expected = failed(Reason::PermissionsMissing, Some(200));
    assert_eq!(test_at(&github.address, &private_key()).await, expected);
}

#[tokio::test]
async fn a_failure_before_a_whole_answer_has_no_status() {
    let key = private_key();
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let without_tls = GitHub::start(|_| Reply::Json(200, json!({}))).await;
    for (address, reason) in [
        (closed, Reason::NoConnection),
        (half_an_answer(true).await, Reason::NoConnection),
        ("https://github.invalid".to_owned(), Reason::NoConnection),
        (
            without_tls.address.replace("http:", "https:"),
            Reason::CertificateOrTls,
        ),
    ] {
        assert_eq!(
            test_at(&address, &key).await,
            failed(reason, None),
            "{address}"
        );
    }
    assert!(
        without_tls.received().is_empty(),
        "a signature went out without TLS"
    );
}

#[tokio::test]
async fn a_text_that_is_no_key_asks_github_for_nothing() {
    let github = GitHub::start(|_| Reply::Json(200, json!({}))).await;
    let app = UsableApp {
        id: 1,
        address: github.address.clone(),
        private_key: "not a key".to_owned(),
    };
    let refused = connection_test::run(&app).await.unwrap_err();
    assert!(matches!(refused, Error::NotConnected));
    assert!(github.received().is_empty());
}
