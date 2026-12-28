//! Each failure of GitHub has its reason after one request, and no text of GitHub goes out.

use std::sync::atomic::Ordering;

use tokio::net::TcpSocket;

use super::*;

#[tokio::test]
async fn each_status_of_github_has_its_reason_after_one_request() {
    let log = Log::default();
    let _guard = log.everything();
    let key = private_key();
    let mut signatures = Vec::new();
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
        signatures.extend(credentials(&received));
    }
    assert_eq!(signatures.len(), 17);
    let mut texts: Vec<_> = signatures.iter().map(String::as_str).collect();
    texts.push(TEXT);
    texts.extend(lines_of(&key));
    log.assert_has_none_of(&texts);
}

#[tokio::test]
async fn an_answer_that_fixes_cannot_read_is_named() {
    let log = Log::default();
    let _guard = log.everything();
    let key = private_key();
    for (case, body) in [
        ("a page", format!("<html>{TEXT}</html>")),
        ("half an object", "{\"id\": 4101".to_owned()),
        ("a list", "[]".to_owned()),
        ("a text", json!(TEXT).to_string()),
        ("no body", String::new()),
        ("no rights", json!({"id": 1, "name": "x"}).to_string()),
    ] {
        let reply = body.clone();
        let github = GitHub::start(move |_| Reply::Text(200, "x-none", "0", reply.clone())).await;
        let expected = failed(Reason::AnswerNotReadable, Some(200));
        assert_eq!(test_at(&github.address, &key).await, expected, "{case}");
    }
    let texts: Vec<_> = lines_of(&key).chain([TEXT]).collect();
    log.assert_has_none_of(&texts);
}

/// Both answers are a good App, so only the size can be the cause.
#[tokio::test]
async fn an_app_of_more_than_5_mb_is_not_readable() {
    // A number and not the constant of the module, so that a change of the constant fails here.
    const LARGEST: usize = 5 * 1024 * 1024;
    let too_large = failed(Reason::AnswerNotReadable, Some(200));
    for (size, expected, requests) in [
        (LARGEST, GithubTest::default(), 2),
        (LARGEST + 1, too_large, 1),
    ] {
        let mut app = json!({
            "id": 1, "name": "x", "html_url": "x", "owner": {"login": "x"},
            "permissions": rights(), "padding": "",
        });
        app["padding"] = json!("x".repeat(size - app.to_string().len()));
        assert_eq!(app.to_string().len(), size);
        let github = GitHub::start(move |request| {
            let is_app = request.operation == "GET /api/v3/app";
            Reply::Json(200, if is_app { app.clone() } else { json!([]) })
        })
        .await;
        let test = test_at(&github.address, &private_key()).await;
        assert_eq!(test, expected, "{size}");
        assert_eq!(github.received().len(), requests, "{size}");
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
    // It keeps the port until the end of the test and does not listen, so nothing else can answer there.
    let closed = TcpSocket::new_v4().unwrap();
    closed.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let closed_address = format!("http://{}", closed.local_addr().unwrap());
    let (cut_address, cut_connections) = half_an_answer(true).await;
    let without_tls = GitHub::start(|_| Reply::Json(200, json!({}))).await;
    for (address, reason) in [
        (closed_address, Reason::NoConnection),
        (cut_address, Reason::NoConnection),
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
    let connections = cut_connections.load(Ordering::SeqCst);
    assert_eq!(connections, 1, "a repeat after a cut answer");
}

/// A second exchange of a code would lose the private key.
#[tokio::test]
async fn a_connection_that_ends_without_an_answer_is_not_repeated() {
    let (address, connections) = hangs_up().await;
    let test = test_at(&address, &private_key()).await;
    assert_eq!(test, failed(Reason::NoConnection, None));
    assert_eq!(connections.load(Ordering::SeqCst), 1);

    let code = Code::read("a-code".to_owned()).unwrap();
    let exchange = Api::at(&address).unwrap().exchange(&code).await;
    let stopped = exchange.err().unwrap();
    let expected = (Reason::NoConnection, None);
    assert_eq!((stopped.reason, stopped.status), expected);
    assert_eq!(connections.load(Ordering::SeqCst), 2);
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
