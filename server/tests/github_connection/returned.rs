//! Who may finish a registration: only the person who started it, in the last hour, one time, with a readable code.

use super::github::{CONVERSION, GitHub};
use super::{APP_ROWS, APPS, CREDENTIAL_ROWS, REGISTRATION_ROWS, Returned};
use super::{connection, end, result, returned, send_return};
use crate::people_access::{GRACE, refusal, set_admin, signed_in};
use crate::{ADA, TestResult, install};

#[tokio::test]
async fn container_a_return_needs_its_person_its_state_and_its_hour() -> TestResult {
    let install = install("github_state", "ada@example.com").await?;
    let database = &install.fixes.database;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let github = GitHub::start().await?;
    let good = returned(&mut ada, &github).await?;
    let unknown = (400, "registration_unknown".to_owned());

    let of_another_person = send_return(&mut grace, &good).await?;
    assert_eq!(refusal(&of_another_person), unknown);
    let mut other_state = good.state.clone();
    let last = other_state.pop().ok_or("no state")?;
    other_state.push(if last == 'A' { 'E' } else { 'A' });
    let halved = good.state[..good.state.len() / 2].to_owned();
    for state in [other_state, halved, good.state.to_lowercase()] {
        assert_ne!(state, good.state);
        let code = good.code.clone();
        let refused = send_return(&mut ada, &Returned { code, state }).await?;
        assert_eq!(refusal(&refused), unknown);
    }
    let age = "UPDATE github.registrations SET created_at = created_at - interval '61 minutes'";
    let back = "UPDATE github.registrations SET created_at = created_at + interval '61 minutes'";
    let aged = sqlx::query(age).execute(database).await?;
    assert_eq!(aged.rows_affected(), 1);
    assert_eq!(refusal(&send_return(&mut ada, &good).await?), unknown);
    sqlx::query(back).execute(database).await?;
    assert!(github.received().is_empty(), "a refused return sent a code");
    assert_eq!(install.fixes.number(APP_ROWS).await?, 0);

    // The same return passes for its person in its hour, so each refusal had its own cause.
    let saved = send_return(&mut ada, &good).await?;
    assert_eq!(result(&saved)?.0, None, "{saved:?}");
    let before = connection(&mut ada).await?;
    for browser in [&mut ada, &mut grace] {
        let again = send_return(browser, &good).await?;
        assert_eq!(refusal(&again), unknown, "a return works one time");
    }
    assert_eq!(github.received_for(CONVERSION).len(), 1);
    assert_eq!(connection(&mut ada).await?, before);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

/// The code becomes a part of an address of GitHub, so no other sign goes into it.
#[tokio::test]
async fn container_a_code_with_another_sign_never_goes_to_github() -> TestResult {
    let install = install("github_code", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let good = returned(&mut ada, &github).await?;
    let invalid = (400, "invalid_request".to_owned());
    let too_long = "a".repeat(201);
    for code in [
        "",
        "..",
        "../../app/hook/config",
        "a/b",
        "a%2Fb",
        "a.b",
        "a b",
        "a?b",
        "a#b",
        "a\r\nb",
        "\u{e9}",
        &too_long,
    ] {
        let wrong = Returned {
            code: code.to_owned(),
            ..good.clone()
        };
        let refused = send_return(&mut ada, &wrong).await?;
        assert_eq!(refusal(&refused), invalid, "{code:?}");
    }
    for body in [
        "{".to_owned(),
        "{}".to_owned(),
        format!(r#"{{"code": "{}"}}"#, good.code),
        format!(r#"{{"state": "{}"}}"#, good.state),
        format!(
            r#"{{"code": "{}", "state": "{}", "address": "https://evil.example"}}"#,
            good.code, good.state
        ),
    ] {
        let refused = ada.send_json("POST", APPS, &body).await?;
        assert_eq!(refusal(&refused), invalid, "{body}");
    }
    assert!(github.received().is_empty(), "a wrong code went to GitHub");

    // The longest code with each permitted kind of sign goes there, and GitHub does not know it.
    let longest = Returned {
        code: format!("aZ09-_{}", "x".repeat(194)),
        ..good.clone()
    };
    let answer = send_return(&mut ada, &longest).await?;
    assert_eq!(result(&answer)?.0.as_deref(), Some("not_found"));
    let saved = send_return(&mut ada, &good).await?;
    assert_eq!(result(&saved)?.0, None, "{saved:?}");
    assert_eq!(install.fixes.number(REGISTRATION_ROWS).await?, 0);
    assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 2);
    end(install, &github, &[&ada], &[ADA]).await
}
