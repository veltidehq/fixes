//! Two saves at the same time run one after the other, so the key always belongs to the saved address.

use serde_json::json;
use sqlx::AssertSqlSafe;

use super::endpoint::{Behaviour, Endpoint};
use super::{KEY, LATER_KEY, MODEL, connection, key_needed, outcome, passed, save, test};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, end, refusal, set_admin, signed_in};
use crate::{ADA, TestResult, error_code, install};

#[tokio::test]
async fn container_two_saves_at_the_same_time_keep_the_key_with_its_address() -> TestResult {
    let install = install("model_race", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let saved = save(&mut ada, &first.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    // Nobody reads or writes the settings before both saves wait.
    let mut barrier = install.fixes.database.begin().await?;
    let lock = "LOCK TABLE agent.model_settings, secrets.credentials IN ACCESS EXCLUSIVE MODE";
    sqlx::query(lock).execute(&mut *barrier).await?;
    let open_barrier = async {
        until_waiting(&install, |requests| requests >= 2).await?;
        Ok(barrier.commit().await?)
    };
    let (first_address, other_address) = (first.address(), other.address());
    let without_key = save(&mut ada, &first_address, "another-model", None);
    let with_key = save(&mut grace, &other_address, MODEL, Some(LATER_KEY));
    let (without_key, with_key, ()) = tokio::try_join!(without_key, with_key, open_barrier)?;
    assert_eq!(with_key.status, 200, "{with_key:?}");
    // The save without a key was the first one, or it finds a key of another address.
    let code = error_code(&without_key);
    let is_one_of_both = matches!((without_key.status, &*code), (200, _) | (400, "key_needed"));
    assert!(is_one_of_both, "{without_key:?}");

    // In each order, the new address and its key are the last ones.
    let now = connection(&mut ada).await?;
    let saved_values = (now["address"].clone(), now["model"].clone());
    assert_eq!(saved_values, (json!(other_address), json!(MODEL)));
    let addresses = "SELECT count(*) FROM agent.model_settings AS settings
         JOIN secrets.credentials AS credential ON credential.address = settings.address";
    assert_eq!(install.fixes.number(addresses).await?, 1);
    let tested = test(&mut ada, &other_address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = other.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {LATER_KEY}"))]);
    assert!(
        first.take_received().is_empty(),
        "a key went to the first address"
    );
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// The order that the lock of a save is for: a save without a key waits while another save moves the key.
// NOTE: the test above passes without the lock when the save without a key writes first, which is the usual order.
#[tokio::test]
async fn container_a_save_without_a_key_reads_the_key_only_after_the_save_before_it() -> TestResult
{
    let install = install("model_in_turn", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let (address, other_address) = (first.address(), other.address());
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    // As another save does it: the lock first, and then the new address in both tables.
    // NOTE: the mode that each write takes. With the mode of Fixes, a weaker lock in Fixes would pass this test.
    let mut earlier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE agent.model_settings IN ROW EXCLUSIVE MODE")
        .execute(&mut *earlier)
        .await?;
    let finish_earlier = async {
        until_waiting(&install, |requests| requests >= 1).await?;
        for table in ["secrets.credentials", "agent.model_settings"] {
            let moved = format!("UPDATE {table} SET address = $1");
            let moved = sqlx::query(AssertSqlSafe(moved)).bind(&other_address);
            assert_eq!(moved.execute(&mut *earlier).await?.rows_affected(), 1);
        }
        Ok(earlier.commit().await?)
    };
    let without_key = save(&mut ada, &address, "another-model", None);
    let (without_key, ()) = tokio::try_join!(without_key, finish_earlier)?;
    // Without the lock, it reads the key before its wait, and then puts the first address back.
    assert_eq!(refusal(&without_key), key_needed());
    let now = connection(&mut ada).await?;
    let saved_values = (now["address"].clone(), now["model"].clone());
    assert_eq!(saved_values, (json!(other_address), json!(MODEL)));
    assert!(first.take_received().is_empty() && other.take_received().is_empty());
    end(install, &[&ada], &[ADA]).await
}
