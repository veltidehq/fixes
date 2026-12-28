//! A token covers one repository and the rights of its task. Fixes refuses a token that GitHub made wider.

use serde_json::{Value, json};

use super::github::{Change, GitHub, TOKEN};
use super::{connect, connection, end, test, tested};
use crate::model_settings::all_rows;
use crate::people_access::signed_in;
use crate::{ADA, TestResult, install};

#[tokio::test]
async fn container_a_token_covers_one_repository_and_the_rights_of_its_task() -> TestResult {
    let install = install("github_token", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let names = ["acme/billing", "acme/invoices", "acme/ledger"].map(str::to_owned);
    let first = github.install("acme", false, &names);
    connect(&mut ada, &github).await?;
    let answer = test(&mut ada).await?;
    assert_eq!(tested(&answer)?["reason"], Value::Null, "{answer:?}");

    let bodies: Vec<_> = github.received_for(TOKEN);
    let bodies: Vec<_> = bodies.into_iter().map(|one| one.body).collect();
    let expected = [
        // Only to list the repositories: the whole installation, and nothing but the names.
        json!({"permissions": {"metadata": "read"}}),
        json!({"repository_ids": [first], "permissions": {"contents": "read"}}),
    ];
    assert_eq!(bodies, expected);
    // No table has a token, also not an encrypted one: the App has two credentials.
    let rows = all_rows(&install).await?;
    let rows: Vec<_> = rows.into_iter().map(|(_, rows)| rows).collect();
    super::assert_no_secret_of(&github, &rows, "the table");
    let credentials = install.fixes.number(super::CREDENTIAL_ROWS).await?;
    assert_eq!(credentials, 2);
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_token_that_covers_more_is_refused() -> TestResult {
    let install = install("github_wide_token", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let names = ["acme/billing", "acme/invoices"].map(str::to_owned);
    github.install("acme", false, &names);
    let connected = connect(&mut ada, &github).await?;
    let changes: [(&str, Change); 7] = [
        ("another repository", |token| {
            token["repositories"] = json!([{"id": 9, "name": "x", "full_name": "acme/x"}]);
        }),
        ("one more repository", |token| {
            if let Some(repositories) = token["repositories"].as_array_mut() {
                repositories.push(json!({"id": 9, "name": "x", "full_name": "acme/x"}));
            }
        }),
        ("all repositories", |token| {
            token["repository_selection"] = json!("all");
        }),
        ("write in place of read", |token| {
            token["permissions"]["contents"] = json!("write");
        }),
        ("one more right", |token| {
            token["permissions"]["issues"] = json!("read");
        }),
        ("a right that nobody asked for", |token| {
            token["permissions"]["workflows"] = json!("write");
        }),
        ("more than read of the names", |token| {
            token["permissions"]["metadata"] = json!("write");
        }),
    ];
    for (case, change) in changes {
        github.change_token(Some(change));
        let answer = test(&mut ada).await?;
        assert_eq!(tested(&answer)?["reason"], "token_too_wide", "{case}");
    }
    // GitHub always adds `metadata: read`, and Fixes permits it.
    github.change_token(None);
    let answer = test(&mut ada).await?;
    assert_eq!(tested(&answer)?["reason"], Value::Null, "{answer:?}");
    assert_eq!(connection(&mut ada).await?, connected);
    end(install, &github, &[&ada], &[ADA]).await
}
