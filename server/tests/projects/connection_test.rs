//! The connection test of a Project: a renamed or moved repository keeps its Project, and each result is saved.

use serde_json::{Value, json};

use super::{ENTRIES, PROJECTS, added, assert_only_lookups, connected, id, read, tested, tokens};
use crate::github_connection::github::{GitHub, Planted, TOKEN};
use crate::github_connection::{connect, end};
use crate::{ADA, TestResult};

fn time(project: &Value) -> &str {
    let time = &project["connection"]["tested_at"];
    time.as_str().unwrap_or_default()
}

fn outcome(project: &Value) -> (&Value, &Value) {
    let connection = &project["connection"];
    (&connection["reason"], &connection["status"])
}

#[tokio::test]
async fn container_a_renamed_or_moved_repository_keeps_its_project() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_renamed").await?;
    github.install("beta", false, &["beta/x".to_owned()]);
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let before = (github.received().len(), tokens(&github).len());
    // A new name, and then a move to another account.
    for name in ["acme/payments", "beta/payments"] {
        github.rename(billing, name);
        let after = tested(&mut ada, &project).await?;
        let expected = json!({
            "id": id(&project),
            "name": "Billing",
            "repository": name,
            "repository_url": format!("{}/{name}", github.address()),
            "connection": {"tested_at": time(&after), "reason": null, "status": null},
            "limits": null,
        });
        assert_eq!(after, expected);
        assert!(time(&after) > time(&project));
        assert_eq!(read(&mut ada, &project).await?, after);
        let list = ada.get(PROJECTS).await?.json()?;
        assert_eq!(list["projects"], json!([after]));
    }
    assert_only_lookups(&github, before.0);
    for token in &tokens(&github)[before.1..] {
        let expected = json!({"repository_ids": [billing], "permissions": {"contents": "read"}});
        assert_eq!(*token, expected);
    }
    // GitHub made these changes, so only the add has an entry.
    assert_eq!(install.fixes.number(ENTRIES).await?, 1);

    // Another repository takes the old name. It is not this Project, and it can get one of its own.
    github.rename(9_001, "acme/billing");
    let after = tested(&mut ada, &project).await?;
    assert_eq!(after["repository"], "beta/payments");
    let other = added(&mut ada, "Billing", "acme/billing").await?;
    assert_ne!(id(&other), id(&project));
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_test_that_fails_saves_its_reason_and_keeps_the_name() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_test_fails").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let mut last = project.clone();
    let mut check = async |reason: Value, status: Value| {
        let after = tested(&mut ada, &project).await?;
        assert_eq!(outcome(&after), (&reason, &status));
        assert!(time(&after) > time(&last), "{after}");
        assert_eq!(read(&mut ada, &project).await?, after, "it is saved");
        for field in ["id", "name", "repository", "repository_url", "limits"] {
            assert_eq!(after[field], project[field], "{reason} {field}");
        }
        last = after;
        TestResult::Ok(())
    };
    github.plant(TOKEN, Planted::Status(500));
    check(json!("github_failed"), json!(500)).await?;
    github.plant(TOKEN, Planted::Status(422));
    check(json!("repository_not_reached"), json!(422)).await?;
    github.remove_planted();
    github.let_a_right_miss("acme", true);
    check(json!("permissions_missing"), json!(200)).await?;
    github.let_a_right_miss("acme", false);
    check(Value::Null, Value::Null).await?;
    // Somebody deleted the repository, or takes it away from the App. Another one with its name does not help.
    github.rename(billing, "elsewhere/billing");
    github.rename(9_001, "acme/billing");
    check(json!("repository_not_reached"), json!(422)).await?;
    github.uninstall();
    check(json!("repository_not_reached"), Value::Null).await?;
    // The reason of the installation that is suspended counts more than the ones that do not have it.
    github.install("beta", false, &["beta/x".to_owned()]);
    github.install("acme", true, &["acme/x".to_owned()]);
    check(json!("app_suspended"), Value::Null).await?;
    // One installation reaches it, so the others do not matter.
    github.rename(billing, "beta/billing");
    let after = tested(&mut ada, &project).await?;
    assert_eq!(outcome(&after), (&Value::Null, &Value::Null));
    assert_eq!(after["repository"], "beta/billing");
    assert_eq!(install.fixes.number(ENTRIES).await?, 1);
    end(install, &github, &[&ada], &[ADA]).await
}

/// Another GitHub server can have another repository with the same ID.
#[tokio::test]
async fn container_an_app_of_another_address_does_not_reach_the_project() -> TestResult {
    let (install, mut ada, old, _) = connected("project_other_app").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let new = GitHub::start().await?;
    // The same IDs as at the old one.
    let names = ["acme/other".to_owned(), "acme/ledger".to_owned()];
    new.install("acme", false, &names);
    connect(&mut ada, &new).await?;
    let before = (old.received().len(), new.received().len());
    let after = tested(&mut ada, &project).await?;
    let expected = (&json!("repository_not_reached"), &Value::Null);
    assert_eq!(outcome(&after), expected);
    assert_eq!(after["repository"], "acme/billing");
    let url = format!("{}/acme/billing", old.address());
    assert_eq!(after["repository_url"], url);
    assert_eq!((old.received().len(), new.received().len()), before);
    // The new server has an own repository with this ID, which gets a Project of its own.
    let other = added(&mut ada, "Other", "acme/other").await?;
    assert_ne!(id(&other), id(&project));
    end(install, &new, &[&ada], &[ADA]).await
}
