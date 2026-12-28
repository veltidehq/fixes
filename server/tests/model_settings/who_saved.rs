//! Each answer says who saved the key and when, and no answer has the key.

use serde_json::{Value, json};

use super::endpoint::{Behaviour, Endpoint};
use super::{
    KEY, MODEL, SETTINGS, TESTS, assert_no_secret, change, connection, key_and_bytes, outcome,
    passed, save, test,
};
use crate::audit_record::{ADA_KING, database_time};
use crate::people_access::{GRACE, end, refusal, set_admin, signed_in};
use crate::running_fixes::encryption_key;
use crate::{ADA, Install, TestResult, install};

/// The ID of the person in the row of the key, which no answer shows.
async fn saved_by(install: &Install) -> TestResult<String> {
    let person = "SELECT saved_by_id::text FROM secrets.credentials";
    Ok(sqlx::query_scalar(person)
        .fetch_one(&install.fixes.database)
        .await?)
}

#[tokio::test]
async fn container_each_answer_names_who_saved_the_key_and_never_the_key() -> TestResult {
    let install = install("model_read", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let mut said = Vec::new();

    let empty = ada.get(SETTINGS).await?;
    assert_eq!(empty.status, 200, "{empty:?}");
    assert_eq!(empty.json()?, json!({"connection": null}));
    assert_eq!(empty.header("cache-control"), Some("no-store"));

    // A person below the role gets no answer, and Fixes does not read the input first.
    let own = install.fixes.url.clone();
    let good = change(&address, MODEL, Some(KEY));
    for (method, path, body) in [
        ("GET", SETTINGS, None),
        ("PUT", SETTINGS, Some(good.as_str())),
        ("PUT", SETTINGS, Some("{")),
        ("POST", TESTS, Some(good.as_str())),
        ("POST", TESTS, Some("{")),
    ] {
        let content = body.map(|body| ("application/json", body));
        let refused = grace.send_body(method, path, Some(&own), content).await?;
        let expected = (403, "forbidden".to_owned());
        assert_eq!(refusal(&refused), expected, "{method} {path} {body:?}");
        said.push(refused.body);
    }
    assert_eq!(connection(&mut ada).await?, Value::Null);
    assert!(endpoint.take_received().is_empty(), "Grace started a test");

    // Fixes removes the spaces around a value, and the `/` at the end of the address.
    let start = database_time(&install).await?;
    let with_spaces = format!("  {address}/ ");
    let saved = save(&mut ada, &with_spaces, &format!(" {MODEL}\t"), Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(saved.header("cache-control"), Some("no-store"));
    let saved_body = saved.json()?;
    let first = saved_body["connection"].clone();
    let saved_at = first["key_saved_at"].as_str().ok_or("no key_saved_at")?;
    let expected = json!({"connection": {
        "address": address, "model": MODEL, "key_saved_at": saved_at, "key_saved_by": "Ada Lovelace",
        "is_key_usable": true,
    }});
    assert_eq!(saved_body, expected, "exactly these fields, so no key");
    // The contract: in UTC, with 6 digits after the second.
    let digits = saved_at
        .strip_suffix('Z')
        .and_then(|time| time.split_once('.'));
    let has_6_digits = digits.is_some_and(|(_, digits)| {
        digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_digit())
    });
    assert!(has_6_digits, "{saved_at} is not in UTC with 6 digits");
    assert_eq!(saved_by(&install).await?, ada_id);
    let in_time = "SELECT $1::timestamptz BETWEEN $2::timestamptz AND clock_timestamp()";
    let in_time: bool = sqlx::query_scalar(in_time)
        .bind(saved_at)
        .bind(&start)
        .fetch_one(&install.fixes.database)
        .await?;
    assert!(in_time, "{saved_at} is not the time of the save");
    said.push(saved.body);

    let read = ada.get(SETTINGS).await?;
    assert_eq!(read.json()?, saved_body, "{read:?}");
    let head = ada.send("HEAD", SETTINGS, None).await?;
    assert_eq!((head.status, head.body.as_str()), (200, ""));
    said.push(read.body);

    // A save without a key keeps the key, its person and its time, also when another Admin saves.
    set_admin(&install, &grace_id, true).await?;
    let renamed = save(&mut grace, &address, "team-model-low", None).await?;
    assert_eq!(renamed.status, 200, "{renamed:?}");
    let mut expected = first.clone();
    expected["model"] = json!("team-model-low");
    assert_eq!(renamed.json()?["connection"], expected);
    said.push(renamed.body);
    // The name is the one of that time: a later name of Ada at the provider does not change it.
    let (ada_later, _) = signed_in(&install, ADA_KING).await?;
    assert_eq!(connection(&mut ada).await?, expected);

    // A save with a key always names the new person and time, also for the same key.
    let replaced = save(&mut grace, &address, "team-model-low", Some(KEY)).await?;
    assert_eq!(replaced.status, 200, "{replaced:?}");
    let second = replaced.json()?["connection"].clone();
    assert_eq!(second["key_saved_by"], "Grace Hopper");
    assert_eq!(saved_by(&install).await?, grace_id);
    let later_at = second["key_saved_at"].as_str().ok_or("no key_saved_at")?;
    let is_later = "SELECT $1::timestamptz > $2::timestamptz";
    let is_later: bool = sqlx::query_scalar(is_later)
        .bind(later_at)
        .bind(saved_at)
        .fetch_one(&install.fixes.database)
        .await?;
    assert!(is_later, "{later_at} is not after {saved_at}");
    said.push(replaced.body);

    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    said.push(tested.body);
    let [setting, bytes] = key_and_bytes(&encryption_key())?;
    assert_no_secret(&said, &[KEY, &setting, &bytes], "the answer");
    let people = [ADA, GRACE, ADA_KING];
    end(install, &[&ada, &grace, &ada_later], &people).await
}
