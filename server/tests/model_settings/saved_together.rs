//! A change of the model settings and its entries are saved together. When one part fails, no part is saved.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::endpoint::{Behaviour, Endpoint};
use super::{
    CREDENTIALS, KEY, LATER_KEY, MODEL, MODEL_SETTINGS, all_rows, assert_no_secret, connection,
    key_needed, outcome, passed, save, test,
};
use crate::audit_record::saved_together::{ENTRY_FAILS, ENTRY_IS_LOST, LOSS, Planted, REFUSAL};
use crate::people_access::{end, refusal, signed_in};
use crate::{ADA, Install, TestResult, install};

const KEY_ENTRY_FAILS: Planted = Planted {
    name: "only the entry of the key fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
         WHEN (NEW.action = 'model_key_saved') EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};
const CHANGE_ENTRY_FAILS: Planted = Planted {
    name: "only the entry of the change fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
         WHEN (NEW.action = 'model_changed') EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};
const CREDENTIAL_FAILS: Planted = Planted {
    name: "the encrypted key is not saved",
    plant: "CREATE TRIGGER planted BEFORE INSERT OR UPDATE ON secrets.credentials
         FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON secrets.credentials",
};
const SETTINGS_FAIL: Planted = Planted {
    name: "the address and the model are not saved",
    plant: "CREATE TRIGGER planted BEFORE INSERT OR UPDATE ON agent.model_settings
         FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON agent.model_settings",
};
/// Fails at the commit, which is after each part of the change.
const COMMIT_FAILS: Planted = Planted {
    name: "the commit fails",
    plant: "CREATE CONSTRAINT TRIGGER planted AFTER INSERT OR UPDATE ON secrets.credentials
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON secrets.credentials",
};

/// The rows that a save can change.
async fn saved_rows(install: &Install) -> TestResult<Vec<(String, String)>> {
    let tables = [
        "access.audit_entries",
        "agent.model_settings",
        "secrets.credentials",
    ];
    let all = all_rows(install).await?;
    let saved: Vec<_> = all
        .into_iter()
        .filter(|(table, _)| tables.contains(&&**table))
        .collect();
    assert_eq!(saved.len(), 3, "{saved:?}");
    Ok(saved)
}

#[tokio::test]
async fn container_a_model_change_and_its_entries_are_saved_together() -> TestResult {
    let install = install("model_together", "ada@example.com").await?;
    let database = &install.fixes.database;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let (address, other_address) = (first.address(), other.address());
    for function in [REFUSAL, LOSS] {
        sqlx::query(function).execute(database).await?;
    }
    let planted = [
        ENTRY_FAILS,
        ENTRY_IS_LOST,
        KEY_ENTRY_FAILS,
        CHANGE_ENTRY_FAILS,
        CREDENTIAL_FAILS,
        SETTINGS_FAIL,
        COMMIT_FAILS,
    ];
    let not_ready = (503, "not_ready".to_owned());

    // The first save: no key, no settings and no entry.
    let before = saved_rows(&install).await?;
    for failure in &planted {
        sqlx::query(failure.plant).execute(database).await?;
        let start = Instant::now();
        let answer = save(&mut ada, &address, MODEL, Some(KEY)).await?;
        assert_eq!(refusal(&answer), not_ready, "{}", failure.name);
        // The page waits 5 s before it says that Fixes gave no answer.
        assert!(start.elapsed() < Duration::from_secs(5), "{}", failure.name);
        assert_eq!(
            install.fixes.number(CREDENTIALS).await?,
            0,
            "{}",
            failure.name
        );
        assert_eq!(
            install.fixes.number(MODEL_SETTINGS).await?,
            0,
            "{}",
            failure.name
        );
        assert_eq!(saved_rows(&install).await?, before, "{}", failure.name);
        assert_eq!(connection(&mut ada).await?, Value::Null, "{}", failure.name);
        sqlx::query(failure.remove).execute(database).await?;
    }
    // The same save without a planted failure passes, so each refusal had that cause.
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    // A later change of each part: the address, the model and the key stay as they were.
    let before = saved_rows(&install).await?;
    for failure in &planted {
        sqlx::query(failure.plant).execute(database).await?;
        let answer = save(&mut ada, &other_address, "another-model", Some(LATER_KEY)).await?;
        assert_eq!(refusal(&answer), not_ready, "{}", failure.name);
        assert_eq!(saved_rows(&install).await?, before, "{}", failure.name);
        sqlx::query(failure.remove).execute(database).await?;
    }
    let refused = test(&mut ada, &other_address, "another-model", None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = first.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(
        keys,
        [Some(format!("Bearer {KEY}"))],
        "the first key still opens"
    );
    assert!(other.take_received().is_empty());

    // A save that needs no entry of the key passes while only that entry fails.
    sqlx::query(KEY_ENTRY_FAILS.plant).execute(database).await?;
    let renamed = save(&mut ada, &address, "another-model", None).await?;
    assert_eq!(renamed.status, 200, "{renamed:?}");
    sqlx::query(KEY_ENTRY_FAILS.remove)
        .execute(database)
        .await?;
    // The log has the cause of each failure above, and no key.
    let log = install.fixes.log_so_far()?;
    assert!(log.contains("a request to the API failed"), "no cause");
    assert_no_secret(&[log], &[KEY, LATER_KEY], "the log");
    end(install, &[&ada], &[ADA]).await
}
