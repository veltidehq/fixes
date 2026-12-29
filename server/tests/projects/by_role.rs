//! What a Maintainer and a Viewer can do with their Project, with the real program and a stand-in GitHub.

use serde_json::json;

use super::{PROJECTS, add, added, connected, id, path, read, save_limits, test, tested};
use crate::github_connection::end;
use crate::github_connection::github::TOKEN;
use crate::people_access::{GRACE, refusal, signed_in};
use crate::project_people::{MAINTAINER, VIEWER, assert_hidden, changed};
use crate::{ADA, TestResult};

const LIMITS: &str = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;

#[tokio::test]
async fn container_a_maintainer_reads_tests_and_limits_the_own_project() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_maintainer").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let ledger = added(&mut ada, "Ledger", "acme/ledger").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    changed(&mut ada, id(&project), &grace_id, MAINTAINER).await?;
    assert_eq!(read(&mut grace, &project).await?, project);

    github.rename(billing, "acme/payments");
    let after = tested(&mut grace, &project).await?;
    assert_eq!(after["repository"], "acme/payments");
    let saved = save_limits(&mut grace, &project, LIMITS).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let mut expected = after.clone();
    expected["limits"] = json!({"runs_at_one_time": 3, "run_time_seconds": 1800});
    assert_eq!(saved.json()?, expected);
    assert_eq!(read(&mut ada, &project).await?, expected);
    let by = "SELECT format('%s %s', person_id, subject_id) FROM access.audit_entries
         WHERE action = 'project_limits_changed'";
    let by: Vec<String> = sqlx::query_scalar(by)
        .fetch_all(&install.fixes.database)
        .await?;
    assert_eq!(by, [format!("{grace_id} {}", id(&project))]);

    // The role is only for this Project, and it adds none.
    let before = github.received().len();
    for answer in [
        grace.get(&path(&ledger)).await?,
        test(&mut grace, &ledger).await?,
        save_limits(&mut grace, &ledger, LIMITS).await?,
    ] {
        assert_hidden(&answer, "another Project");
    }
    let answer = add(&mut grace, "Other", "acme/other").await?;
    assert_eq!(refusal(&answer), (403, "forbidden".to_owned()));
    assert_eq!(github.received().len(), before, "a request went out");
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_viewer_only_reads_the_own_project() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_viewer").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    changed(&mut ada, id(&project), &grace_id, VIEWER).await?;
    github.rename(billing, "acme/payments");
    let before = github.received_for(TOKEN).len();
    assert_hidden(&test(&mut grace, &project).await?, "a test");
    let saved = save_limits(&mut grace, &project, LIMITS).await?;
    assert_hidden(&saved, "the limits");
    assert_eq!(github.received_for(TOKEN).len(), before);
    let answer = add(&mut grace, "Other", "acme/ledger").await?;
    assert_eq!(refusal(&answer), (403, "forbidden".to_owned()));

    assert_eq!(read(&mut grace, &project).await?, project);
    let list = grace.get(PROJECTS).await?.json()?;
    assert_eq!(list, json!({"projects": [project], "next_cursor": null}));
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}
