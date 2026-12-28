//! When the database does not answer, each operation of GitHub says so in less than 5 s, and GitHub gets no request.

use std::time::{Duration, Instant};

use super::github::GitHub;
use super::{SETTINGS, connect, connection, end, returned, send_return, start, started, test};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{refusal, signed_in};
use crate::{ADA, TestResult, install};

#[tokio::test]
async fn container_each_operation_of_github_gives_up_on_a_silent_database() -> TestResult {
    let install = install("github_silent", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let connected = connect(&mut ada, &github).await?;
    let form = started(&mut ada, &github.address()).await?;
    let returned = returned(&mut ada, &github).await?;
    let before = github.received().len();

    let mut other = install.fixes.database.begin().await?;
    let lock =
        "LOCK TABLE github.app, github.registrations, secrets.credentials IN ACCESS EXCLUSIVE MODE";
    sqlx::query(lock).execute(&mut *other).await?;
    for case in ["read", "start", "form", "return", "test"] {
        let begin = Instant::now();
        let answer = match case {
            "read" => ada.get(SETTINGS).await?,
            "start" => start(&mut ada, &github.address(), None).await?,
            "form" => ada.get(&form).await?,
            "return" => send_return(&mut ada, &returned).await?,
            _ => test(&mut ada).await?,
        };
        assert_eq!(refusal(&answer), (503, "not_ready".to_owned()), "{case}");
        // PostgreSQL gave up in this time too. If it did not, each new try would keep one more connection.
        until_waiting(&install, |requests| requests == 0).await?;
        assert!(begin.elapsed() < Duration::from_secs(5), "{case}");
    }
    assert_eq!(github.received().len(), before, "a request went out");

    other.commit().await?;
    // The same questions get their answers now, so the lock was the cause.
    assert_eq!(connection(&mut ada).await?, connected, "nothing is saved");
    assert_eq!(ada.get(&form).await?.status, 200);
    let saved = send_return(&mut ada, &returned).await?;
    assert_eq!(super::result(&saved)?.0, None, "{saved:?}");
    end(install, &github, &[&ada], &[ADA]).await
}
