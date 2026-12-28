//! The limits of a Project: both or none, each in its range, and one entry for each change.

use serde_json::{Value, json};

use super::{ENTRIES, PROJECTS, added, connected, id, read, save_limits, tested};
use crate::github_connection::end;
use crate::people_access::refusal;
use crate::{ADA, TestResult};

fn limits(runs: i32, seconds: i32) -> String {
    json!({"runs_at_one_time": runs, "run_time_seconds": seconds}).to_string()
}

#[tokio::test]
async fn container_limits_are_saved_with_one_entry_for_each_change() -> TestResult {
    let (install, mut ada, github, _) = connected("project_limits").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    assert_eq!(project["limits"], Value::Null, "Fixes has no default");
    // The same limits again write nothing. The first and the last ones are the ends of each range.
    for (runs, seconds, entries) in [
        (1, 60, 2),
        (1, 60, 2),
        (1, 120, 3),
        (100, 86_400, 4),
        (100, 86_400, 4),
    ] {
        let answer = save_limits(&mut ada, &project, &limits(runs, seconds)).await?;
        assert_eq!(answer.status, 200, "{answer:?}");
        let mut expected = project.clone();
        expected["limits"] = json!({"runs_at_one_time": runs, "run_time_seconds": seconds});
        assert_eq!(answer.json()?, expected);
        assert_eq!(read(&mut ada, &project).await?, expected);
        assert_eq!(install.fixes.number(ENTRIES).await?, entries);
    }
    let newest = "SELECT format('%s %s %s %s %s', action, subject_kind, subject_id, project_id, project_name)
         FROM access.audit_entries ORDER BY created_at DESC, id DESC LIMIT 1";
    let newest: String = sqlx::query_scalar(newest)
        .fetch_one(&install.fixes.database)
        .await?;
    let id = id(&project);
    assert_eq!(
        newest,
        format!("project_limits_changed project {id} {id} Billing")
    );

    let before = read(&mut ada, &project).await?;
    for wrong in [
        limits(0, 60),
        limits(101, 60),
        limits(1, 0),
        limits(1, 90),
        limits(1, 86_460),
        r#"{"runs_at_one_time": 3}"#.to_owned(),
        r#"{"run_time_seconds": 60}"#.to_owned(),
        r#"{"runs_at_one_time": 3, "run_time_seconds": null}"#.to_owned(),
        r#"{"runs_at_one_time": "3", "run_time_seconds": 60}"#.to_owned(),
        r#"{"runs_at_one_time": 1.5, "run_time_seconds": 60}"#.to_owned(),
        "[3, 60]".to_owned(),
    ] {
        let answer = save_limits(&mut ada, &project, &wrong).await?;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(&answer), expected, "{wrong}");
    }
    assert_eq!(read(&mut ada, &project).await?, before);
    assert_eq!(install.fixes.number(ENTRIES).await?, 4);
    // A test changes no limit.
    assert_eq!(
        tested(&mut ada, &project).await?["limits"],
        before["limits"]
    );
    end(install, &github, &[&ada], &[ADA]).await
}

/// The database holds the rules too, for a later module that writes there.
#[tokio::test]
async fn container_the_database_refuses_limits_outside_the_range() -> TestResult {
    let (install, mut ada, github, _) = connected("project_limits_check").await?;
    added(&mut ada, "Billing", "acme/billing").await?;
    let change = "UPDATE projects.projects SET runs_at_one_time = $1, run_time_seconds = $2";
    for (runs, seconds) in [
        (Some(1), None),
        (None, Some(60)),
        (Some(0), Some(60)),
        (Some(101), Some(60)),
        (Some(1), Some(59)),
        (Some(1), Some(61)),
        (Some(1), Some(86_460)),
    ] {
        let refused = sqlx::query(change).bind(runs).bind(seconds);
        let refused = refused.execute(&install.fixes.database).await;
        assert!(refused.is_err(), "{runs:?} {seconds:?}");
    }
    let good = sqlx::query(change).bind(1).bind(60);
    good.execute(&install.fixes.database).await?;
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_an_unknown_project_is_not_found() -> TestResult {
    let (install, mut ada, github, _) = connected("project_unknown").await?;
    let own = ada.address().to_owned();
    let good = limits(3, 1_800);
    let before = github.received().len();
    for id in [
        "019b7000-0000-7000-8000-000000000099",
        "not-a-uuid",
        "%20",
        "1",
    ] {
        let path = format!("{PROJECTS}/{id}");
        let read = ada.get(&path).await?;
        let tested = ada
            .send("POST", &format!("{path}/tests"), Some(&own))
            .await?;
        let saved = ada
            .send_json("PUT", &format!("{path}/limits"), &good)
            .await?;
        for answer in [read, tested, saved] {
            assert_eq!(refusal(&answer), (404, "not_found".to_owned()), "{id}");
        }
    }
    assert_eq!(github.received().len(), before);
    assert_eq!(install.fixes.number(ENTRIES).await?, 0);
    end(install, &github, &[&ada], &[ADA]).await
}
