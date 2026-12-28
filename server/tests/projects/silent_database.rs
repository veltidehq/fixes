//! When the database does not answer, each operation of a Project says so in less than 5 s.

use std::time::{Duration, Instant};

use super::{PROJECT_ROWS, PROJECTS, add, added, connected, path, read, save_limits, test};
use crate::github_connection::github::TOKEN;
use crate::github_connection::{end, until};
use crate::people_access::refusal;
use crate::people_access::role_changes::until_waiting;
use crate::{ADA, TestResult};

const LOCK: &str = "LOCK TABLE projects.projects, github.app IN ACCESS EXCLUSIVE MODE";

#[tokio::test]
async fn container_each_operation_of_a_project_gives_up_on_a_silent_database() -> TestResult {
    let (install, mut ada, github, _) = connected("project_silent").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let before = github.received().len();
    let mut other = install.fixes.database.begin().await?;
    sqlx::query(LOCK).execute(&mut *other).await?;
    let limits = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;
    let not_ready = (503, "not_ready".to_owned());
    for case in ["list", "read", "add", "limits", "test"] {
        let begin = Instant::now();
        let answer = match case {
            "list" => ada.get(PROJECTS).await?,
            "read" => ada.get(&path(&project)).await?,
            "add" => add(&mut ada, "Other", "acme/ledger").await?,
            "limits" => save_limits(&mut ada, &project, limits).await?,
            _ => test(&mut ada, &project).await?,
        };
        assert_eq!(refusal(&answer), not_ready, "{case}");
        until_waiting(&install, |requests| requests == 0).await?;
        assert!(begin.elapsed() < Duration::from_secs(5), "{case}");
    }
    assert_eq!(github.received().len(), before, "a request went out");
    other.commit().await?;
    assert_eq!(read(&mut ada, &project).await?, project);

    // The database goes away while GitHub answers. After GitHub, an add and a test give up in this time too.
    for case in ["add", "test"] {
        let before = github.received_for(TOKEN).len();
        github.hold();
        let go_away = async {
            let arrived = async || Ok(github.received_for(TOKEN).len() > before);
            until("the token", arrived).await?;
            let mut other = install.fixes.database.begin().await?;
            sqlx::query(LOCK).execute(&mut *other).await?;
            github.release();
            Ok((other, Instant::now()))
        };
        let ask = async {
            match case {
                "add" => add(&mut ada, "Other", "acme/ledger").await,
                _ => test(&mut ada, &project).await,
            }
        };
        let (answer, (other, begin)) = tokio::try_join!(ask, go_away)?;
        assert_eq!(refusal(&answer), not_ready, "{case}");
        assert!(begin.elapsed() < Duration::from_secs(5), "{case}");
        other.commit().await?;
        assert_eq!(read(&mut ada, &project).await?, project, "{case}");
    }
    assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 1);
    end(install, &github, &[&ada], &[ADA]).await
}
