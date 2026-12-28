//! What a new App needs, so that Fixes saves it.

use super::*;

const ADDRESS: &str = "https://git.example";
const CODE: &str = "a-code-that-no-log-may-have";

fn new_app(change: impl Fn(&mut Value)) -> Value {
    let mut app = json!({
        "id": 4101,
        "slug": "fixes-acme",
        "name": "Fixes acme",
        "html_url": "https://git.example/github-apps/fixes-acme",
        "owner": {"login": "acme", "id": 7},
        "permissions": rights(),
        "events": [],
        "client_id": "x",
        "client_secret": "a-client-secret",
        "webhook_secret": "a-webhook-secret",
        "pem": private_key(),
    });
    change(&mut app);
    app
}

/// `None` when Fixes can use the App.
fn problem_of(app: Value) -> Option<Reason> {
    let app = serde_json::from_value::<NewApp>(app);
    app.map_or(Some(Reason::AnswerNotReadable), |app| {
        problem(&app, ADDRESS)
    })
}

#[test]
fn an_app_needs_its_id_its_key_its_secret_its_page_and_each_right() {
    assert_eq!(problem_of(new_app(|_| {})), None);
    let more = new_app(|app| {
        app["permissions"]["contents"] = json!("admin");
        app["permissions"]["checks"] = json!("read");
    });
    assert_eq!(problem_of(more), None, "a higher right is good");

    let changes: [(&str, Value); 13] = [
        ("id", Value::Null),
        ("id", json!("4101")),
        ("id", json!(u64::MAX)),
        ("name", json!(" ")),
        ("owner", Value::Null),
        (
            "pem",
            json!("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n"),
        ),
        ("webhook_secret", Value::Null),
        ("webhook_secret", json!("")),
        ("html_url", json!("javascript:alert(1)")),
        ("html_url", json!("http://git.example/github-apps/x")),
        ("html_url", json!("https://git.example.evil.example/x")),
        ("html_url", json!("https://ada@git.example/x")),
        ("html_url", json!("https://git.example/x?next=y")),
    ];
    for (field, value) in changes {
        let app = new_app(|app| app[field] = value.clone());
        assert_eq!(
            problem_of(app),
            Some(Reason::AnswerNotReadable),
            "{field} {value}"
        );
    }
    for right in ["contents", "issues", "metadata", "pull_requests"] {
        for value in [Value::Null, json!("none")] {
            let app = new_app(|app| {
                let rights = app["permissions"].as_object_mut().unwrap();
                rights.remove(right);
                if !value.is_null() {
                    rights.insert(right.to_owned(), value.clone());
                }
            });
            assert_eq!(
                problem_of(app),
                Some(Reason::PermissionsMissing),
                "{right} {value}"
            );
        }
    }
}

/// With the code, anybody can get the private key.
#[tokio::test]
async fn an_exchange_writes_no_credential_and_no_text_of_github_to_the_log() {
    let log = Log::default();
    let _guard = log.everything();
    let app = new_app(|_| {});
    for (status, body, is_good) in [
        (201, app.to_string(), true),
        (201, format!("{app} {TEXT}"), false),
        (500, TEXT.to_owned(), false),
    ] {
        let github = GitHub::start(move |_| Reply::Text(status, "x-none", "0", body.clone())).await;
        let api = Api::at(&github.address).unwrap();
        let code = Code::read(CODE.to_owned()).unwrap();
        let new = api.exchange(&code).await.ok();
        // The check of the App reads the whole key.
        let checked = new.map(|answer| problem(&answer.body, ADDRESS));
        assert_eq!(checked, is_good.then_some(None), "{status}");
        let received = github.received();
        assert_eq!(received.len(), 1);
        let path = format!("POST /api/v3/app-manifests/{CODE}/conversions");
        assert_eq!(received[0].operation, path);
    }
    // The library gives an error with the whole address, and that has the code.
    let (address, _) = hangs_up().await;
    let code = Code::read(CODE.to_owned()).unwrap();
    let without_answer = Api::at(&address).unwrap().exchange(&code).await;
    assert!(without_answer.is_err());
    let text = |field: &str| app[field].as_str().unwrap();
    let mut secrets = vec![CODE, TEXT, text("webhook_secret"), text("client_secret")];
    secrets.extend(lines_of(text("pem")));
    log.assert_has_none_of(&secrets);
}
