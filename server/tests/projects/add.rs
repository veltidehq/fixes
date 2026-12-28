//! The add of a Project: a new ID, one Project for each repository, one entry, and nothing after a failure.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    ENTRIES, PROJECT_ROWS, PROJECTS, add, added, assert_only_lookups, connected, fields, id, read,
    tokens,
};
use crate::audit_record::saved_together::{ENTRY_FAILS, ENTRY_IS_LOST, LOSS, Planted, REFUSAL};
use crate::github_connection::github::{GitHub, INSTALLATIONS, Planted as Answer, TOKEN};
use crate::github_connection::{end, until};
use crate::people_access::{refusal, signed_in};
use crate::running_fixes::{Browser, other_encryption_key};
use crate::{ADA, TestResult, install};

type Entry = (String, String, String, String, String, String, String, bool);

#[tokio::test]
async fn container_an_add_gives_the_project_its_own_id_and_one_entry() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_add").await?;
    let before = github.received().len();
    let answer = add(&mut ada, "  Billing ", " ACME/Billing ").await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let body = answer.json()?;
    let project = &body["project"];
    let own_id = Uuid::parse_str(id(project))?;
    assert_eq!(own_id.get_version_num(), 7);
    let at = project["connection"]["tested_at"]
        .as_str()
        .ok_or("no time")?;
    assert!(at.ends_with('Z') && at.len() == 27, "{at}");
    let expected = json!({
        "id": id(project),
        "name": "Billing",
        // As GitHub writes it.
        "repository": "acme/billing",
        "repository_url": format!("{}/acme/billing", github.address()),
        "connection": {"tested_at": at, "reason": null, "status": null},
        "limits": null,
    });
    assert_eq!(
        body,
        json!({"project": expected, "reason": null, "status": null})
    );
    assert_eq!(read(&mut ada, project).await?, expected);

    // One token for exactly this repository, and no other call.
    assert_only_lookups(&github, before);
    let token = json!({"repositories": ["Billing"], "permissions": {"contents": "read"}});
    assert_eq!(tokens(&github), [token]);

    let entries = "SELECT action, person_name, subject_kind, subject_id::text, subject_name,
             project_id::text, project_name, run_id IS NULL AND subject_email IS NULL
         FROM access.audit_entries WHERE action LIKE 'project%'";
    let entries: Vec<Entry> = sqlx::query_as(entries)
        .fetch_all(&install.fixes.database)
        .await?;
    let [entry] = &entries[..] else {
        return Err(format!("not one entry: {entries:?}").into());
    };
    let expected = [
        "project_added",
        "Ada Lovelace",
        "project",
        id(project),
        "Billing",
        id(project),
        "Billing",
    ];
    let words = [
        &entry.0, &entry.1, &entry.2, &entry.3, &entry.4, &entry.5, &entry.6,
    ];
    assert_eq!(words, expected);
    assert!(entry.7);
    let saved: (String, i64) =
        sqlx::query_as("SELECT github_address, repository_id FROM projects.projects")
            .fetch_one(&install.fixes.database)
            .await?;
    assert_eq!(saved, (github.address(), i64::try_from(billing)?));

    // Two Projects can have the same name, but each has a repository of its own.
    let second = added(&mut ada, "Billing", "acme/ledger").await?;
    assert_ne!(id(&second), id(project));
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_repository_has_one_project() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_taken").await?;
    let taken = (409, "repository_taken".to_owned());
    // Two adds together: both have their token before one of them saves.
    let mut second_tab = Browser::at(ada.address());
    second_tab.cookies = ada.cookies.clone();
    github.hold();
    let release = async {
        let both = async || Ok(github.received_for(TOKEN).len() == 2);
        until("both adds", both).await?;
        github.release();
        Ok(())
    };
    let one = add(&mut ada, "One", "acme/billing");
    let other = add(&mut second_tab, "Other", "acme/billing");
    let (one, other, ()) = tokio::try_join!(one, other, release)?;
    let (done, refused) = if one.status == 200 {
        (one, other)
    } else {
        (other, one)
    };
    assert_eq!(done.status, 200, "{done:?}");
    assert_eq!(refusal(&refused), taken);

    // As after a lost answer. A new name of the repository is still the same repository.
    for repository in ["acme/billing", "ACME/BILLING"] {
        let again = add(&mut ada, "Again", repository).await?;
        assert_eq!(refusal(&again), taken, "{repository}");
    }
    github.rename(billing, "acme/payments");
    let again = add(&mut ada, "Again", "acme/payments").await?;
    assert_eq!(refusal(&again), taken);
    assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 1);
    assert_eq!(install.fixes.number(ENTRIES).await?, 1);
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_add_that_fails_gives_the_reason_and_saves_nothing() -> TestResult {
    let (install, mut ada, github, _) = connected("project_add_fails").await?;
    let refused =
        |reason: &str, status: Value| json!({"project": null, "reason": reason, "status": status});
    let mut answers = Vec::new();
    for (repository, status) in [
        // Not selected for the App, and an owner without it.
        ("acme/secret", json!(422)),
        ("other/billing", Value::Null),
    ] {
        let answer = add(&mut ada, "Billing", repository).await?;
        let expected = refused("repository_not_reached", status);
        assert_eq!(answer.json()?, expected, "{repository}");
        answers.push(answer.body);
    }
    for (operation, planted, reason, status) in [
        (INSTALLATIONS, Answer::Status(401), "key_refused", 401),
        (INSTALLATIONS, Answer::Status(500), "github_failed", 500),
        (TOKEN, Answer::Status(429), "too_many_requests", 429),
        (TOKEN, Answer::Status(403), "request_refused", 403),
        (
            TOKEN,
            Answer::Body("[]".to_owned()),
            "answer_not_readable",
            200,
        ),
    ] {
        github.plant(operation, planted);
        let answer = add(&mut ada, "Billing", "acme/billing").await?;
        assert_eq!(answer.json()?, refused(reason, json!(status)));
        answers.push(answer.body);
        github.remove_planted();
    }
    github.change_token(Some(|token| {
        token["permissions"]["contents"] = json!("write");
    }));
    let answer = add(&mut ada, "Billing", "acme/billing").await?;
    assert_eq!(answer.json()?, refused("token_too_wide", json!(201)));
    github.change_token(None);
    github.let_a_right_miss("acme", true);
    let answer = add(&mut ada, "Billing", "acme/billing").await?;
    assert_eq!(answer.json()?, refused("permissions_missing", json!(200)));
    github.let_a_right_miss("acme", false);
    github.install("old", true, &["old/x".to_owned()]);
    let answer = add(&mut ada, "Billing", "old/x").await?;
    assert_eq!(answer.json()?, refused("app_suspended", Value::Null));

    let secrets = github.secrets();
    let secrets: Vec<_> = secrets.iter().map(String::as_str).collect();
    crate::model_settings::assert_no_secret(&answers, &secrets, "the answer");
    assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 0);
    assert_eq!(install.fixes.number(ENTRIES).await?, 0);
    // The same add passes when GitHub works, so each failure was the cause.
    added(&mut ada, "Billing", "acme/billing").await?;
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_add_needs_an_app_that_fixes_can_use() -> TestResult {
    let mut install = install("project_no_app", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let not_connected = (400, "not_connected".to_owned());
    let answer = add(&mut ada, "Billing", "acme/billing").await?;
    assert_eq!(refusal(&answer), not_connected);

    let github = GitHub::start().await?;
    github.install("acme", false, &["acme/billing".to_owned()]);
    crate::github_connection::connect(&mut ada, &github).await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let key = other_encryption_key();
    install.fixes.start_again_with_encryption_key(&key).await?;
    let before = github.received().len();
    let answer = add(&mut ada, "Other", "acme/billing").await?;
    assert_eq!(refusal(&answer), not_connected);
    let answer = super::test(&mut ada, &project).await?;
    assert_eq!(refusal(&answer), not_connected);
    assert_eq!(read(&mut ada, &project).await?, project, "nothing is saved");
    assert_eq!(github.received().len(), before);
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_add_that_fixes_cannot_read_is_refused() -> TestResult {
    let (install, mut ada, github, _) = connected("project_add_input").await?;
    let before = github.received().len();
    let long = "a".repeat(101);
    for body in [
        json!({"name": "", "repository": "acme/billing"}),
        json!({"name": long, "repository": "acme/billing"}),
        json!({"name": "a\u{0}b", "repository": "acme/billing"}),
        json!({"name": "Billing", "repository": "billing"}),
        json!({"name": "Billing", "repository": "https://github.com/acme/billing"}),
        json!(["Billing", "acme/billing"]),
    ] {
        let answer = ada.send_json("POST", PROJECTS, &body.to_string()).await?;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(&answer), expected, "{body}");
    }
    assert_eq!(github.received().len(), before);
    assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 0);
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_project_and_its_entry_are_saved_together() -> TestResult {
    let (install, mut ada, github, _) = connected("project_together").await?;
    let database = &install.fixes.database;
    for function in [REFUSAL, LOSS] {
        sqlx::query(function).execute(database).await?;
    }
    let project_fails = Planted {
        name: "the commit fails after the entry",
        plant: "CREATE CONSTRAINT TRIGGER planted AFTER INSERT OR UPDATE ON projects.projects
             DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
        remove: "DROP TRIGGER planted ON projects.projects",
    };
    let planted = [ENTRY_FAILS, ENTRY_IS_LOST, project_fails];
    let not_ready = (503, "not_ready".to_owned());
    for failure in &planted {
        sqlx::query(failure.plant).execute(database).await?;
        let answer = add(&mut ada, "Billing", "acme/billing").await?;
        assert_eq!(refusal(&answer), not_ready, "{}", failure.name);
        sqlx::query(failure.remove).execute(database).await?;
        assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 0);
        assert_eq!(install.fixes.number(ENTRIES).await?, 0);
    }
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let limits = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;
    for failure in &planted {
        sqlx::query(failure.plant).execute(database).await?;
        let answer = super::save_limits(&mut ada, &project, limits).await?;
        assert_eq!(refusal(&answer), not_ready, "{}", failure.name);
        sqlx::query(failure.remove).execute(database).await?;
        assert_eq!(read(&mut ada, &project).await?, project, "{}", failure.name);
        assert_eq!(install.fixes.number(ENTRIES).await?, 1);
    }
    assert_eq!(fields(&project).len(), 6);
    end(install, &github, &[&ada], &[ADA]).await
}
