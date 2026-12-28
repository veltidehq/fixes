//! What can happen while GitHub makes the App: a second return, a browser that leaves, a role that goes away.

use std::cell::Cell;
use std::time::Duration;

use serde_json::Value;
use tokio::time::sleep;

use super::github::{CONVERSION, GitHub};
use super::{APP_ROWS, CREDENTIAL_ROWS};
use super::{connect, connection, end, result, returned, send_return, until};
use crate::people_access::{GRACE, refusal, set_admin, signed_in};
use crate::running_fixes::Browser;
use crate::{ADA, TestResult, install};

const ENTRIES: &str = "SELECT count(*) FROM access.audit_entries WHERE action LIKE 'github%'";
/// The connections that wait for a lock.
const WAITING: &str = "SELECT count(*) FROM pg_stat_activity
     WHERE datname = current_database() AND wait_event_type = 'Lock'";

#[tokio::test]
async fn container_two_returns_together_make_one_connection() -> TestResult {
    let install = install("github_two_returns", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let returned = returned(&mut ada, &github).await?;
    // The same page in a second tab.
    let mut second_tab = Browser::at(ada.address());
    second_tab.cookies = ada.cookies.clone();

    github.hold();
    let answered = Cell::new(0);
    let send = async |browser: &mut Browser| {
        let answer = send_return(browser, &returned).await;
        answered.set(answered.get() + 1);
        answer
    };
    // Both are on their way: at GitHub, at a lock, or answered already.
    let release = async {
        until("both returns", async || {
            let at_github = i64::try_from(github.received_for(CONVERSION).len())?;
            let at_a_lock = install.fixes.number(WAITING).await?;
            Ok(at_github >= 1 && at_github + at_a_lock + answered.get() >= 2)
        })
        .await?;
        github.release();
        Ok(())
    };
    let (one, other, ()) = tokio::try_join!(send(&mut ada), send(&mut second_tab), release)?;
    let (done, refused) = match one.status {
        200 => (one, other),
        _ => (other, one),
    };
    let (reason, connected) = result(&done)?;
    assert_eq!(reason, None, "{done:?}");
    let expected = (400, "registration_unknown".to_owned());
    assert_eq!(refusal(&refused), expected);
    assert_eq!(connection(&mut ada).await?, connected);
    assert_eq!(install.fixes.number(APP_ROWS).await?, 1);
    assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 2);
    assert_eq!(install.fixes.number(ENTRIES).await?, 3);
    end(install, &github, &[&ada], &[ADA]).await
}

/// GitHub gives the key one time, so the save must not end with the connection of the browser.
#[tokio::test]
async fn container_the_save_goes_on_when_the_browser_leaves() -> TestResult {
    let install = install("github_browser_leaves", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let returned = returned(&mut ada, &github).await?;

    github.hold();
    let mut leaving = Browser::at(ada.address());
    leaving.cookies = ada.cookies.clone();
    // The end of `select!` drops the request, which closes its connection.
    tokio::select! {
        answer = send_return(&mut leaving, &returned) => {
            return Err(format!("GitHub got no code: {answer:?}").into());
        }
        arrived = until("the exchange", async || Ok(!github.received().is_empty())) => arrived?,
    }
    // NOTE: these answers give Fixes the time to see the closed connection. Without them, a wrong server can pass.
    for _ in 0..20 {
        assert_eq!(ada.get("/healthz").await?.status, 200);
    }
    assert_eq!(connection(&mut ada).await?, Value::Null);
    github.release();
    until("the connection", async || {
        Ok(install.fixes.number(APP_ROWS).await? == 1)
    })
    .await?;
    let connected = connection(&mut ada).await?;
    assert_eq!(connected["connected_by"], "Ada Lovelace", "{connected}");
    assert_eq!(install.fixes.number(ENTRIES).await?, 3);

    // The person opens the page again: the registration is over, and GitHub gets no second request.
    let again = send_return(&mut ada, &returned).await?;
    let expected = (400, "registration_unknown".to_owned());
    assert_eq!(refusal(&again), expected);
    assert_eq!(github.received_for(CONVERSION).len(), 1);
    end(install, &github, &[&ada], &[ADA]).await
}

/// Without its browser, no connection makes the stop of the server wait for the save.
#[tokio::test]
async fn container_a_stop_waits_for_a_return_without_its_browser() -> TestResult {
    let mut install = install("github_stop", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let returned = returned(&mut ada, &github).await?;

    github.hold();
    tokio::select! {
        answer = send_return(&mut ada, &returned) => {
            return Err(format!("GitHub got no code: {answer:?}").into());
        }
        arrived = until("the exchange", async || Ok(!github.received().is_empty())) => arrived?,
    }
    let log = install.fixes.log.clone();
    let answers_late = async {
        until("the stop signal", async || {
            Ok(std::fs::read_to_string(&log)?.contains("Fixes got a stop signal"))
        })
        .await?;
        // Nothing shows that the server waits, so it gets time for the mistake: to stop without the return.
        sleep(Duration::from_millis(500)).await;
        let is_stopped = std::fs::read_to_string(&log)?.contains("Fixes stopped");
        assert!(!is_stopped, "the server stopped before GitHub answered");
        github.release();
        Ok(())
    };
    tokio::try_join!(install.fixes.start_again_with(&[]), answers_late)?;
    assert_eq!(install.fixes.number(APP_ROWS).await?, 1);
    assert_eq!(install.fixes.number(ENTRIES).await?, 3);
    end(install, &github, &[&ada], &[ADA]).await
}

/// A replacement can wait for another transaction, and its time is the one after the wait.
#[tokio::test]
async fn container_a_replacement_that_waits_for_a_lock_has_the_time_after_it() -> TestResult {
    let install = install("github_late_time", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    connect(&mut ada, &github).await?;
    let returned = returned(&mut ada, &github).await?;

    let mut lock = install.fixes.database.begin().await?;
    // NOTE: a lock of the row, because a lock of the table would also hold back the time of the insert.
    sqlx::query("SELECT 1 FROM github.app FOR UPDATE")
        .execute(&mut *lock)
        .await?;
    let end_of_the_wait = async {
        until("the lock", async || {
            Ok(install.fixes.number(WAITING).await? == 1)
        })
        .await?;
        let now: String = sqlx::query_scalar("SELECT clock_timestamp()::text")
            .fetch_one(&mut *lock)
            .await?;
        lock.commit().await?;
        Ok(now)
    };
    let (saved, end_of_the_wait) =
        tokio::try_join!(send_return(&mut ada, &returned), end_of_the_wait)?;
    assert_eq!(result(&saved)?.0, None, "{saved:?}");
    let is_later: bool =
        sqlx::query_scalar("SELECT connected_at > $1::text::timestamptz FROM github.app")
            .bind(end_of_the_wait)
            .fetch_one(&install.fixes.database)
            .await?;
    assert!(is_later, "the time is the one before the wait");
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_role_lost_during_the_wait_saves_nothing() -> TestResult {
    let install = install("github_role_gone", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let github = GitHub::start().await?;
    let returned = returned(&mut grace, &github).await?;

    github.hold();
    let take_role = async {
        until("the exchange", async || Ok(!github.received().is_empty())).await?;
        set_admin(&install, &grace_id, false).await?;
        github.release();
        Ok(())
    };
    let (late, ()) = tokio::try_join!(send_return(&mut grace, &returned), take_role)?;
    assert_eq!(refusal(&late), (403, "forbidden".to_owned()));
    for rows in [APP_ROWS, CREDENTIAL_ROWS, ENTRIES] {
        assert_eq!(install.fixes.number(rows).await?, 0, "{rows}");
    }
    assert_eq!(connection(&mut ada).await?, Value::Null);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}
