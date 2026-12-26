//! Input that Fixes cannot use, an address against the rule, and a database that is silent: nothing is saved or sent.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::endpoint::{Behaviour, Endpoint};
use super::{
    CREDENTIALS, KEY, MODEL, MODEL_SETTINGS, SETTINGS, TESTS, assert_no_secret, connection,
    outcome, passed, save, test,
};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{end, refusal, signed_in};
use crate::{ADA, TestResult, install};

/// Each body that Fixes cannot read as a `ModelChange`. Each one but "no body" holds the key, which no answer may repeat.
fn unreadable(address: &str) -> Vec<(&'static str, String)> {
    let good = json!({"address": address, "model": MODEL, "key": KEY});
    let whole = good.to_string();
    let with = |field: &str, value: Value| {
        let mut change = good.clone();
        change[field] = value;
        change.to_string()
    };
    let without = |field: &str| {
        let mut change = good.clone();
        change.as_object_mut().map(|fields| fields.remove(field));
        change.to_string()
    };
    let long_address = format!("{address}/{}", "a".repeat(2001 - address.len() - 1));
    assert_eq!(long_address.len(), 2001);
    vec![
        ("an unknown field", with("api_key", json!(KEY))),
        ("no address", without("address")),
        ("no model", without("model")),
        ("an empty address", with("address", json!(""))),
        ("an empty model", with("model", json!(""))),
        ("an empty key", with("key", json!(""))),
        ("only spaces as the address", with("address", json!("  "))),
        ("only spaces as the model", with("model", json!(" \t"))),
        ("only spaces as the key", with("key", json!("   "))),
        (
            "an address of 2,001 signs",
            with("address", json!(long_address)),
        ),
        (
            "a model of 2,001 signs",
            with("model", json!("m".repeat(2001))),
        ),
        (
            "a key of 8,001 signs",
            with(
                "key",
                json!(format!("{KEY}{}", "k".repeat(8001 - KEY.len()))),
            ),
        ),
        // A line break in a header starts a new header of the attacker.
        (
            "a line break in the key",
            with("key", json!(format!("{KEY}\r\nX-Other: 1"))),
        ),
        (
            "a control sign in the key",
            with("key", json!(format!("{KEY}\u{0}"))),
        ),
        ("a number as the model", with("model", json!(4))),
        ("a list", format!("[{good}]")),
        ("only the key", json!(KEY).to_string()),
        // Without only its last sign, so that it still holds the key.
        ("half a body", whole[..whole.len() - 1].to_owned()),
        ("no body", String::new()),
    ]
}

/// Each address against the rule: `https`, or `http` only for this machine, without user, query or fragment.
fn not_permitted() -> Vec<String> {
    let mut addresses: Vec<_> = [
        "http://model.example/v1",
        "http://127.0.0.1.example/v1",
        "http://192.168.1.10:8000/v1",
        "ftp://127.0.0.1/v1",
        "https://name@model.example/v1",
        "https://model.example/v1?api-version=1",
        "https://model.example/v1#part",
    ]
    .map(str::to_owned)
    .into();
    // Some people put the key in the address. Fixes refuses it and does not repeat it.
    addresses.push(format!("https://name:{KEY}@model.example/v1"));
    addresses.push(format!("http://127.0.0.1:8000/v1?key={KEY}"));
    addresses
}

#[tokio::test]
async fn container_input_that_fixes_cannot_use_is_refused_and_changes_nothing() -> TestResult {
    let install = install("model_refused", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let entries = "SELECT count(*) FROM access.audit_entries";
    let entries_before = install.fixes.number(entries).await?;
    let mut said = Vec::new();

    let bodies = unreadable(&address);
    assert_eq!(bodies.len(), 19);
    for (case, body) in &bodies {
        for (method, path) in [("PUT", SETTINGS), ("POST", TESTS)] {
            let refused = ada.send_json(method, path, body).await?;
            let expected = (400, "invalid_request".to_owned());
            assert_eq!(refusal(&refused), expected, "{method}: {case}");
            said.push(refused.body);
        }
    }
    let addresses = not_permitted();
    assert_eq!(addresses.len(), 9);
    for (position, wrong) in addresses.iter().enumerate() {
        for (case, answer) in [
            ("save", save(&mut ada, wrong, MODEL, Some(KEY)).await?),
            ("test", test(&mut ada, wrong, MODEL, Some(KEY)).await?),
        ] {
            let expected = (400, "address_not_permitted".to_owned());
            // The message has no address, because two of them hold the key.
            assert_eq!(refusal(&answer), expected, "{case} of address {position}");
            said.push(answer.body);
        }
    }
    assert_no_secret(&said, &[KEY], "the refusal");
    assert!(
        endpoint.take_received().is_empty(),
        "a refused request went out"
    );
    assert_eq!(connection(&mut ada).await?, Value::Null);
    assert_eq!(install.fixes.number(CREDENTIALS).await?, 0);
    assert_eq!(install.fixes.number(MODEL_SETTINGS).await?, 0);
    assert_eq!(install.fixes.number(entries).await?, entries_before);

    // The largest values pass, so the size was the cause of the refusals above.
    let long_address = format!("{address}/{}", "a".repeat(2000 - address.len() - 1));
    let long_key = format!("{KEY}{}", "k".repeat(8000 - KEY.len()));
    let saved = save(&mut ada, &long_address, &"m".repeat(2000), Some(&long_key)).await?;
    assert_eq!(saved.status, 200, "the largest values");
    let tested = test(&mut ada, &long_address, &"m".repeat(2000), None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = endpoint.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {long_key}"))]);
    end(install, &[&ada], &[ADA]).await
}

/// A database that is down or silent: the page waits 5 s for an answer.
#[tokio::test]
async fn container_a_silent_database_gets_an_answer_in_time_and_no_request_goes_out() -> TestResult
{
    let install = install("model_silent", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;

    let mut other = install.fixes.database.begin().await?;
    let lock = "LOCK TABLE agent.model_settings, secrets.credentials IN ACCESS EXCLUSIVE MODE";
    sqlx::query(lock).execute(&mut *other).await?;
    for case in ["read", "save", "save without a key", "test without a key"] {
        let start = Instant::now();
        let answer = match case {
            "read" => ada.get(SETTINGS).await?,
            "save" => save(&mut ada, &address, "another-model", Some(KEY)).await?,
            "save without a key" => save(&mut ada, &address, "another-model", None).await?,
            _ => test(&mut ada, &address, MODEL, None).await?,
        };
        assert_eq!(refusal(&answer), (503, "not_ready".to_owned()), "{case}");
        // PostgreSQL gave up in this time too. If it did not, each new try would keep one more connection.
        until_waiting(&install, |requests| requests == 0).await?;
        assert!(start.elapsed() < Duration::from_secs(5), "{case}");
    }
    assert!(endpoint.take_received().is_empty(), "a request went out");

    // A test with the key of the field does not ask the database for the settings.
    let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    assert_eq!(endpoint.take_received().len(), 1);

    other.commit().await?;
    // The same questions get their answers now, so the lock was the cause.
    assert_eq!(connection(&mut ada).await?, before, "nothing is saved");
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    // The log has the cause of each 503, and the key of none of these requests.
    let log = install.fixes.log_so_far()?;
    assert_eq!(log.matches("a request to the API failed").count(), 4);
    assert_no_secret(&[log], &[KEY], "the log");
    end(install, &[&ada], &[ADA]).await
}
