//! No log line of any level has the private key, a secret, a code, a token or a text of GitHub.

use super::github::{APP, CONVERSION, GitHub, Planted};
use super::{
    APPS, RETURN_PATH, assert_good_requests, assert_no_secret_of, connect, result, returned,
    send_return, test, tested,
};
use crate::install_with_sign_in::install_with_log;
use crate::people_access::{refusal, signed_in};
use crate::{ADA, TestResult};

#[tokio::test]
async fn container_no_log_line_of_any_level_has_a_secret_of_github() -> TestResult {
    // Each level of each library, because a library can log the address or the headers of a request.
    let install = install_with_log("github_log", "ada@example.com", "trace").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    github.install("acme", false, &["acme/billing".to_owned()]);

    // An exchange that GitHub refuses, one with an App that Fixes cannot use, and a good one.
    let first = returned(&mut ada, &github).await?;
    github.plant(CONVERSION, Planted::Status(500));
    // The browser first opens the page at the address with the code.
    let page = format!("{RETURN_PATH}?code={}&state={}", first.code, first.state);
    assert_eq!(ada.get(&page).await?.status, 200);
    let failed = send_return(&mut ada, &first).await?;
    assert_eq!(result(&failed)?.0.as_deref(), Some("github_failed"));
    github.remove_planted();
    github.change_new_app(Some(|app| app["webhook_secret"] = serde_json::Value::Null));
    let unusable = send_return(&mut ada, &first).await?;
    let reason = result(&unusable)?.0;
    assert_eq!(reason.as_deref(), Some("answer_not_readable"));
    github.change_new_app(None);
    connect(&mut ada, &github).await?;

    // A refused return that has a good code, and half a body that still has it.
    let second = returned(&mut ada, &github).await?;
    let body = format!(r#"{{"code": "{}", "state": "#, second.code);
    let refused = ada.send_json("POST", APPS, &body).await?;
    assert_eq!(refusal(&refused), (400, "invalid_request".to_owned()));
    for planted in [None, Some(Planted::Status(401)), Some(Planted::Status(500))] {
        if let Some(planted) = planted {
            github.plant(APP, planted);
        }
        let answer = test(&mut ada).await?;
        tested(&answer)?;
    }

    assert_good_requests(&github);
    // The two parts of the key, the two secrets and the code of each App, and the signatures and tokens of the tests.
    assert!(github.secrets().len() > 12, "the stand-in has few secrets");
    let log = install.fixes.stop().await?;
    let has_the_lowest_level = log.contains(r#""level":"TRACE""#);
    assert!(
        has_the_lowest_level,
        "the log has no line of the level trace"
    );
    assert_no_secret_of(&github, &[log], "the log");
    Ok(())
}
