//! A save of the model that waited: the person can lose the role Admin after the role check.

use std::time::Duration;

use tokio::time::{sleep, timeout};

use super::{KEY, LATER_KEY, MODEL, connection, save};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, end, refusal, set_admin, signed_in};
use crate::{ADA, TestResult, install};

const ADDRESS: &str = "https://models.example/v1";
const ENTRIES: &str = "SELECT count(*) FROM access.audit_entries";
/// The connections that wait for a lock, also for the lock of one row.
const WAITING: &str = "SELECT count(*) FROM pg_stat_activity
     WHERE datname = current_database() AND wait_event_type = 'Lock'";

#[tokio::test]
async fn container_a_save_that_waited_checks_the_role_again() -> TestResult {
    let install = install("model_role_gone", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let saved = save(&mut ada, ADDRESS, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;
    let entries = install.fixes.number(ENTRIES).await?;

    for key in [Some(LATER_KEY), None] {
        set_admin(&install, &grace_id, true).await?;
        // The save of Grace waits here, so its role check is over.
        let mut earlier = install.fixes.database.begin().await?;
        sqlx::query("LOCK TABLE agent.model_settings IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *earlier)
            .await?;
        let take_role = async {
            until_waiting(&install, |requests| requests >= 1).await?;
            set_admin(&install, &grace_id, false).await?;
            Ok(earlier.commit().await?)
        };
        let late = save(&mut grace, ADDRESS, "another-model", key);
        let (late, ()) = tokio::try_join!(late, take_role)?;
        assert_eq!(refusal(&late), (403, "forbidden".to_owned()));
        assert_eq!(connection(&mut ada).await?, before);
        assert_eq!(install.fixes.number(ENTRIES).await?, entries);
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// After the check, the role stays until the save ends. So no entry of a change comes after the end of the role.
#[tokio::test]
async fn container_the_role_stays_until_a_checked_save_ends() -> TestResult {
    let install = install("model_role_stays", "ada@example.com").await?;
    let (ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;

    // The save writes the key after its check of the role, so it waits here with the role checked.
    let mut barrier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE secrets.credentials IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let saved = save(&mut grace, ADDRESS, MODEL, Some(KEY));
    let take_role = async {
        until_waiting(&install, |requests| requests >= 1).await?;
        set_admin(&install, &grace_id, false).await
    };
    let open_barrier = async {
        let both_wait = async {
            while install.fixes.number(WAITING).await? < 2 {
                sleep(Duration::from_millis(20)).await;
            }
            TestResult::Ok(())
        };
        let in_time = timeout(Duration::from_secs(10), both_wait).await;
        in_time.map_err(|_| "the role went away during the save")??;
        Ok(barrier.commit().await?)
    };
    let (saved, (), ()) = tokio::try_join!(saved, take_role, open_barrier)?;
    assert_eq!(saved.status, 200, "{saved:?}");
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
