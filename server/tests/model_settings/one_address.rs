//! AC4 and SEC-8: the key goes only to the complete address with which it was saved, and never after a redirect.

use serde_json::json;

use super::endpoint::{Behaviour, Endpoint};
use super::{
    KEY, LATER_KEY, MODEL, assert_no_secret, connection, key_and_bytes, key_needed, outcome,
    passed, save, test,
};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, end, refusal, set_admin, signed_in};
use crate::running_fixes::{encryption_key, other_encryption_key};
use crate::{ADA, TestResult, error_code, install};

const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];

#[tokio::test]
async fn container_a_redirect_gets_no_request_and_no_key() -> TestResult {
    let install = install("model_redirect", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = first.address();
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    let elsewhere = format!("{}/chat/completions", other.address());
    let same = format!("{address}/chat/completions");
    let targets = [&*elsewhere, &*same, "/v2/chat/completions"];
    // With the key of the field, and with the saved one.
    for key in [Some(KEY), None] {
        for status in REDIRECTS {
            for target in targets {
                first.set(Behaviour::Redirect(status, target.to_owned()));
                let tested = test(&mut ada, &address, MODEL, key).await?;
                let expected = (Some("redirect".to_owned()), Some(u64::from(status)));
                assert_eq!(outcome(&tested)?, expected, "{status} to {target}");
                // One request to the address of the Admin, and none to the address of the redirect.
                let received = first.take_received();
                let paths: Vec<_> = received.iter().map(|one| one.path.as_str()).collect();
                assert_eq!(paths, ["/v1/chat/completions"], "{status} to {target}");
                assert!(other.take_received().is_empty(), "{status} to {target}");
            }
        }
    }

    // Without the redirect, the same test passes, so the redirect was the cause.
    first.set(Behaviour::CallsTheTool);
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_saved_key_goes_only_to_the_address_of_its_save() -> TestResult {
    let install = install("model_one_address", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = first.address();

    // Without a saved key, a request without a key has nothing to send.
    let nothing = save(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&nothing), key_needed());
    let nothing = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&nothing), key_needed());

    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;
    let entries = "SELECT count(*) FROM access.audit_entries";
    let entries_before = install.fixes.number(entries).await?;

    // Another host, another path, another name for the same machine, and another port.
    let other_path = address.replace("/v1", "/v2");
    let other_name = address.replace("127.0.0.1", "localhost");
    let below = format!("{address}/more");
    let above = address.replace("/v1", "");
    for new in [&other.address(), &other_path, &other_name, &below, &above] {
        assert_ne!(new, &address);
        let refused = save(&mut ada, new, MODEL, None).await?;
        assert_eq!(refusal(&refused), key_needed(), "save {new}");
        let refused = test(&mut ada, new, MODEL, None).await?;
        assert_eq!(refusal(&refused), key_needed(), "test {new}");
    }
    assert!(first.take_received().is_empty(), "the key went out");
    assert!(other.take_received().is_empty(), "the key went out");
    assert_eq!(connection(&mut ada).await?, before, "nothing is saved");
    assert_eq!(install.fixes.number(entries).await?, entries_before);

    // The same address in the way that Fixes saved it: with spaces and one `/` at its end.
    let tested = test(&mut ada, &format!(" {address}/ "), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = first.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {KEY}"))]);

    // A new address with its key replaces both, and the first address needs the key again.
    let moved = save(&mut ada, &other.address(), MODEL, Some(LATER_KEY)).await?;
    assert_eq!(moved.status, 200, "{moved:?}");
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let tested = test(&mut ada, &other.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = other.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {LATER_KEY}"))]);
    assert!(
        first.take_received().is_empty(),
        "the first address got a key"
    );
    end(install, &[&ada], &[ADA]).await
}

/// Somebody who can write to the database moves the encrypted key to an address of their own.
#[tokio::test]
async fn container_a_key_that_somebody_moved_to_another_address_does_not_open() -> TestResult {
    let install = install("model_moved_key", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let saved = save(&mut ada, &first.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    let tables = ["secrets.credentials", "agent.model_settings"];
    let move_to = async |address: String| {
        for table in tables {
            let moved = format!("UPDATE {table} SET address = $1");
            let moved = sqlx::query(sqlx::AssertSqlSafe(moved)).bind(&address);
            let moved = moved.execute(&install.fixes.database).await?;
            assert_eq!(moved.rows_affected(), 1, "{table}");
        }
        TestResult::Ok(())
    };
    move_to(other.address()).await?;
    let refused = test(&mut ada, &other.address(), MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let refused = save(&mut ada, &other.address(), "another-model", None).await?;
    assert_eq!(refusal(&refused), key_needed());
    assert!(other.take_received().is_empty(), "the moved key went out");
    assert!(first.take_received().is_empty());

    // Back at its address, the same value opens, so the address was the cause.
    move_to(first.address()).await?;
    let tested = test(&mut ada, &first.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    assert_eq!(first.take_received().len(), 1);
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_new_encryption_key_needs_the_model_key_again() -> TestResult {
    let mut install = install("model_new_encryption_key", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;

    let (old, new) = (encryption_key(), other_encryption_key());
    install.fixes.start_again_with_encryption_key(&new).await?;
    // Fixes still says who saved the key and when, but it cannot open the value.
    assert_eq!(connection(&mut ada).await?, before);
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let refused = save(&mut ada, &address, "another-model", None).await?;
    assert_eq!(refusal(&refused), key_needed());
    assert!(endpoint.take_received().is_empty());
    assert_eq!(connection(&mut ada).await?, before, "nothing is saved");

    let again = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(again.status, 200, "{again:?}");
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    // With the first encryption key again, the first value does not come back.
    install.fixes.start_again_with_encryption_key(&old).await?;
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());

    let log = install.fixes.log_so_far()?;
    let ([old, old_bytes], [new, new_bytes]) = (key_and_bytes(&old)?, key_and_bytes(&new)?);
    let secrets = [KEY, &old, &old_bytes, &new, &new_bytes];
    assert_no_secret(&[log], &secrets, "the log");
    end(install, &[&ada], &[ADA]).await
}

/// Two saves at the same time run one after the other, so the key always belongs to the saved address.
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

/// A proxy reads each request to an `http` address, also the key. An `https` address gets a tunnel, which it cannot read.
#[tokio::test]
async fn container_an_http_address_uses_no_proxy() -> TestResult {
    let mut install = install("model_no_proxy", "ada@example.com").await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let proxy = Endpoint::start(Behaviour::CallsTheTool).await?;
    let proxy_address = proxy.address().replace("/v1", "");
    // The identity provider of the test is at 127.0.0.1, so only `localhost` could go through the proxy.
    let settings = [
        ("HTTP_PROXY", &*proxy_address),
        ("http_proxy", &*proxy_address),
        ("NO_PROXY", "127.0.0.1"),
    ];
    install.fixes.start_again_with(&settings).await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let address = endpoint.address().replace("127.0.0.1", "localhost");
    let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    assert_eq!(endpoint.take_received().len(), 1);
    assert!(proxy.take_received().is_empty(), "the proxy got the key");
    end(install, &[&ada], &[ADA]).await
}
