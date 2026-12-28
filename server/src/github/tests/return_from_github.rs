//! What a new App needs, so that Fixes saves it.

use super::*;

const ADDRESS: &str = "https://git.example";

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
        "client_secret": "x",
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
