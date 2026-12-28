//! Each failure of GitHub has its own reason, no text of GitHub goes out, and nothing is saved.

use serde_json::{Value, json};

use super::github::{APP, CONVERSION, Change, GitHub, INSTALLATIONS, Planted, REPOSITORIES, TOKEN};
use super::{APP_ROWS, CREDENTIAL_ROWS, Returned};
use super::{
    assert_no_secret_of, connect, connection, end, read_form, result, returned, send_return,
    started, test, tested,
};
use crate::model_settings::endpoint::closed_address;
use crate::people_access::signed_in;
use crate::running_fixes::Answer;
use crate::{ADA, TestResult, install};

/// What GitHub does, the reason and the status that Fixes gives.
fn failures(elsewhere: &str) -> Vec<(Planted, &'static str, u16)> {
    vec![
        (Planted::Status(401), "key_refused", 401),
        (Planted::Status(404), "not_found", 404),
        (Planted::Status(429), "too_many_requests", 429),
        (
            Planted::StatusWith(403, "x-ratelimit-remaining", "0"),
            "too_many_requests",
            403,
        ),
        (
            Planted::StatusWith(403, "retry-after", "60"),
            "too_many_requests",
            403,
        ),
        (Planted::Status(403), "request_refused", 403),
        (Planted::Status(422), "request_refused", 422),
        (Planted::Status(500), "github_failed", 500),
        (Planted::Status(503), "github_failed", 503),
        (Planted::Redirect(elsewhere.to_owned()), "redirect", 302),
    ]
}

/// Good statuses with a body that Fixes cannot use.
fn unreadable() -> [Planted; 2] {
    [
        Planted::Body("<html>internal-text</html>".to_owned()),
        Planted::Body("{\"id\": 4101".to_owned()),
    ]
}

/// More than 5 MB, in an App that is good in all other ways.
fn make_too_large(app: &mut Value) {
    app["padding"] = json!("x".repeat(5 * 1024 * 1024));
}

#[tokio::test]
async fn container_a_failed_exchange_names_its_reason_and_can_be_tried_again() -> TestResult {
    let install = install("github_failures", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let other = GitHub::start().await?;
    let returned = returned(&mut ada, &github).await?;
    let mut answers = Vec::new();
    let mut sent = 0;
    for (planted, reason, status) in failures(&other.address()) {
        let case = format!("{planted:?}");
        github.plant(CONVERSION, planted);
        let answer = send_return(&mut ada, &returned).await?;
        let expected = json!({"connection": null, "reason": reason, "status": status});
        assert_eq!(answer.json()?, expected, "{case}");
        answers.push(answer.body);
        sent += 1;
        // Fixes repeats nothing by itself.
        assert_eq!(github.received().len(), sent, "{case}");
    }
    for planted in unreadable() {
        github.plant(CONVERSION, planted);
        let answer = send_return(&mut ada, &returned).await?;
        let expected = json!({"connection": null, "reason": "answer_not_readable", "status": 200});
        assert_eq!(answer.json()?, expected);
        answers.push(answer.body);
    }
    assert!(other.received().is_empty(), "Fixes followed a redirect");
    assert_no_secret_of(&github, &answers, "the answer");
    assert_eq!(install.fixes.number(APP_ROWS).await?, 0);
    assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 0);

    // Try again in the page sends the same return, which passes when GitHub works again.
    github.remove_planted();
    let saved = send_return(&mut ada, &returned).await?;
    assert_eq!(result(&saved)?.0, None, "{saved:?}");
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_github_that_does_not_connect_names_the_cause() -> TestResult {
    let install = install("github_no_answer", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let closed = closed_address()?.replace("/v1", "");
    for (address, reason) in [
        (closed, "no_connection"),
        (github.address_with_tls(), "certificate_or_tls"),
    ] {
        let form = started(&mut ada, &address).await?;
        let form = read_form(&ada.get(&form).await?)?;
        let (_, state) = form.action.split_once("?state=").ok_or("no state")?;
        let returned = Returned {
            code: "a-code-of-the-test".to_owned(),
            state: state.to_owned(),
        };
        let answer = send_return(&mut ada, &returned).await?;
        let expected = json!({"connection": null, "reason": reason, "status": null});
        assert_eq!(answer.json()?, expected, "{address}");
    }
    assert_eq!(install.fixes.number(APP_ROWS).await?, 0);
    crate::people_access::end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_app_that_fixes_cannot_use_is_not_saved() -> TestResult {
    let install = install("github_bad_app", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let changes: [(&str, &str, Change); 13] = [
        ("more than 5 MB", "answer_not_readable", make_too_large),
        ("no App ID", "answer_not_readable", |app| {
            app["id"] = Value::Null;
        }),
        ("no key", "answer_not_readable", |app| {
            app["pem"] = Value::Null;
        }),
        ("another text as the key", "answer_not_readable", |app| {
            app["pem"] = json!("not a key");
        }),
        ("a broken key", "answer_not_readable", |app| {
            let broken = app["pem"].as_str().unwrap_or("").replacen('A', "", 5);
            app["pem"] = json!(broken);
        }),
        ("no webhook secret", "answer_not_readable", |app| {
            app["webhook_secret"] = Value::Null;
        }),
        ("an empty webhook secret", "answer_not_readable", |app| {
            app["webhook_secret"] = json!("");
        }),
        ("a page on another site", "answer_not_readable", |app| {
            app["html_url"] = json!("https://evil.example/github-apps/fixes");
        }),
        ("a page that is a script", "answer_not_readable", |app| {
            app["html_url"] = json!("javascript:alert(1)");
        }),
        ("no rights", "permissions_missing", |app| {
            app["permissions"] = json!({});
        }),
        ("one right is missing", "permissions_missing", |app| {
            app["permissions"] =
                json!({"contents": "write", "issues": "write", "metadata": "read"});
        }),
        ("one right is only read", "permissions_missing", |app| {
            app["permissions"]["contents"] = json!("read");
        }),
        ("another right is only read", "permissions_missing", |app| {
            app["permissions"]["issues"] = json!("read");
        }),
    ];
    for (case, reason, change) in changes {
        github.change_new_app(Some(change));
        let returned = returned(&mut ada, &github).await?;
        let answer = send_return(&mut ada, &returned).await?;
        let expected = json!({"connection": null, "reason": reason, "status": 201});
        assert_eq!(answer.json()?, expected, "{case}");
        assert_no_secret_of(&github, &[answer.body], case);
        assert_eq!(connection(&mut ada).await?, Value::Null, "{case}");
        assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 0, "{case}");
    }
    // The same steps without a change pass, so each change was the cause.
    github.change_new_app(None);
    connect(&mut ada, &github).await?;
    end(install, &github, &[&ada], &[ADA]).await
}

/// The reason and the status of a test.
fn said(answer: &Answer) -> TestResult<(Value, Value)> {
    let body = tested(answer)?;
    Ok((body["reason"].clone(), body["status"].clone()))
}

#[tokio::test]
async fn container_a_failed_test_names_its_reason() -> TestResult {
    let install = install("github_test_fails", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let other = GitHub::start().await?;
    github.install("acme", false, &["acme/billing".to_owned()]);
    let connected = connect(&mut ada, &github).await?;
    let mut answers = Vec::new();
    for (planted, reason, status) in failures(&other.address()) {
        let case = format!("{planted:?}");
        github.plant(APP, planted);
        let answer = test(&mut ada).await?;
        assert_eq!(said(&answer)?, (json!(reason), json!(status)), "{case}");
        answers.push(answer.body);
    }
    for planted in unreadable() {
        github.plant(APP, planted);
        let answer = test(&mut ada).await?;
        assert_eq!(said(&answer)?, (json!("answer_not_readable"), json!(200)));
        answers.push(answer.body);
    }
    // A failure of a later request is not a pass either.
    for operation in [INSTALLATIONS, REPOSITORIES, TOKEN] {
        github.remove_planted();
        github.plant(operation, Planted::Status(500));
        let answer = test(&mut ada).await?;
        let expected = (json!("github_failed"), json!(500));
        assert_eq!(said(&answer)?, expected, "{operation}");
        answers.push(answer.body);
    }
    github.remove_planted();
    let answer = test(&mut ada).await?;
    assert_eq!(tested(&answer)?["reason"], Value::Null, "{answer:?}");

    github.change_app(make_too_large)?;
    let answer = test(&mut ada).await?;
    assert_eq!(said(&answer)?, (json!("answer_not_readable"), json!(200)));
    answers.push(answer.body);
    github.change_app(|app| app["padding"] = Value::Null)?;

    // Somebody took a right away at GitHub.
    github.change_app(|app| app["permissions"]["pull_requests"] = json!("read"))?;
    let answer = test(&mut ada).await?;
    assert_eq!(said(&answer)?, (json!("permissions_missing"), json!(200)));
    answers.push(answer.body);
    assert!(other.received().is_empty(), "Fixes followed a redirect");
    assert_no_secret_of(&github, &answers, "the answer");
    // A test saves nothing.
    assert_eq!(connection(&mut ada).await?, connected);
    end(install, &github, &[&ada], &[ADA]).await
}
