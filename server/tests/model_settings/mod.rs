//! The model settings with the real program: the key is encrypted, nobody reads it, and it goes to one address.

mod audit;
mod connection_test;
pub(crate) mod endpoint;
mod log;
mod one_address;
mod refused;
mod saved_together;
mod upgrade;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde_json::{Map, Value, json};
use sqlx::AssertSqlSafe;

use crate::audit_record::{ADA_KING, database_time};
use crate::people_access::{GRACE, end, refusal, set_admin, signed_in};
use crate::running_fixes::{Answer, Browser, encryption_key};
use crate::{ADA, Install, TestResult, install};
use endpoint::{Behaviour, Endpoint};

pub(crate) const SETTINGS: &str = "/api/v1/model-settings";
pub(crate) const TESTS: &str = "/api/v1/model-tests";
/// The key of the model endpoint, which no answer, log line or row may have.
pub(crate) const KEY: &str = "do-not-show-this-model-key";
/// A key that replaces the first one.
pub(crate) const LATER_KEY: &str = "do-not-show-the-later-model-key";
pub(crate) const MODEL: &str = "team-model-high";
const CREDENTIALS: &str = "SELECT count(*) FROM secrets.credentials";
const MODEL_SETTINGS: &str = "SELECT count(*) FROM agent.model_settings";

/// A `ModelChange` as the page sends it. Without a key, it has no field `key`.
pub(crate) fn change(address: &str, model: &str, key: Option<&str>) -> String {
    let mut change = json!({"address": address, "model": model});
    if let Some(key) = key {
        change["key"] = json!(key);
    }
    change.to_string()
}

/// Save in the panel Model.
pub(crate) async fn save(
    browser: &mut Browser,
    address: &str,
    model: &str,
    key: Option<&str>,
) -> TestResult<Answer> {
    let body = change(address, model, key);
    browser.send_json("PUT", SETTINGS, &body).await
}

/// Test in the panel Model.
pub(crate) async fn test(
    browser: &mut Browser,
    address: &str,
    model: &str,
    key: Option<&str>,
) -> TestResult<Answer> {
    let body = change(address, model, key);
    browser.send_json("POST", TESTS, &body).await
}

/// The reason and the HTTP status of a test that Fixes did. No reason is a pass.
pub(crate) fn outcome(answer: &Answer) -> TestResult<(Option<String>, Option<u64>)> {
    assert_eq!(answer.status, 200, "{answer:?}");
    let body = answer.json()?;
    let mut fields: Vec<_> = body.as_object().into_iter().flat_map(Map::keys).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["reason", "status"], "{body}");
    let (reason, status) = (&body["reason"], &body["status"]);
    assert!(reason.is_null() || reason.is_string(), "{body}");
    assert!(status.is_null() || status.is_u64(), "{body}");
    Ok((reason.as_str().map(str::to_owned), status.as_u64()))
}

pub(crate) fn passed() -> Option<String> {
    None
}

pub(crate) fn key_needed() -> (u16, String) {
    (400, "key_needed".to_owned())
}

/// The connection that Fixes names now, which is `null` before the first save.
pub(crate) async fn connection(browser: &mut Browser) -> TestResult<Value> {
    let settings = browser.get(SETTINGS).await?;
    assert_eq!(settings.status, 200, "{settings:?}");
    Ok(settings.json()?["connection"].clone())
}

/// Each form in which a row or a text can hold a secret: as it is, in hex as `bytea` shows it, and in base64.
pub(crate) fn forms_of(secret: &str) -> [String; 4] {
    let hex = secret.bytes().map(|byte| format!("{byte:02x}")).collect();
    [
        secret.to_owned(),
        hex,
        STANDARD.encode(secret),
        STANDARD_NO_PAD.encode(secret),
    ]
}

/// An encryption key as its setting has it, and its 32 bytes, which are text in these tests.
pub(crate) fn key_and_bytes(setting: &str) -> TestResult<[String; 2]> {
    let bytes = String::from_utf8(STANDARD.decode(setting)?)?;
    Ok([setting.to_owned(), bytes])
}

/// Fails when a text has a secret in one of its forms. The message gives only the positions, as CodeQL wants it.
pub(crate) fn assert_no_secret(texts: &[String], secrets: &[&str], place: &str) {
    assert!(!texts.is_empty() && !secrets.is_empty(), "{place}");
    for (text_position, text) in texts.iter().enumerate() {
        for (secret_position, secret) in secrets.iter().enumerate() {
            assert!(secret.len() >= 8, "secret {secret_position} is too short");
            for (form, value) in forms_of(secret).iter().enumerate() {
                let is_absent = !text.contains(value.as_str());
                assert!(
                    is_absent,
                    "{place} {text_position} has secret {secret_position} in form {form}"
                );
            }
        }
    }
}

/// Each table of the database with all its rows as one JSON text.
pub(crate) async fn all_rows(install: &Install) -> TestResult<Vec<(String, String)>> {
    let database = &install.fixes.database;
    let tables = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema') ORDER BY 1";
    let tables: Vec<String> = sqlx::query_scalar(tables).fetch_all(database).await?;
    let mut all = Vec::new();
    for table in tables {
        let rows =
            format!("SELECT coalesce(json_agg(row_to_json(one))::text, '[]') FROM {table} AS one");
        let rows: String = sqlx::query_scalar(AssertSqlSafe(rows))
            .fetch_one(database)
            .await?;
        all.push((table, rows));
    }
    Ok(all)
}

/// The values of `secrets.credentials` that are text or bytes. The encrypted key is one of them.
async fn credential_values(install: &Install) -> TestResult<String> {
    let columns = "SELECT string_agg(format('%I::text', column_name), ', ' ORDER BY column_name)
         FROM information_schema.columns
         WHERE table_schema = 'secrets' AND table_name = 'credentials'
             AND data_type IN ('bytea', 'text', 'character varying')";
    let columns: Option<String> = sqlx::query_scalar(columns)
        .fetch_one(&install.fixes.database)
        .await?;
    let columns = columns.ok_or("secrets.credentials has no column of text or bytes")?;
    let values = format!("SELECT concat_ws(' | ', {columns}) FROM secrets.credentials");
    Ok(sqlx::query_scalar(AssertSqlSafe(values))
        .fetch_one(&install.fixes.database)
        .await?)
}

/// AC1: after a save, no table has the key, and Fixes can still send it.
#[tokio::test]
async fn container_the_database_has_only_the_encrypted_key() -> TestResult {
    let install = install("model_encrypted", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;

    let saved = save(&mut ada, &endpoint.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(install.fixes.number(CREDENTIALS).await?, 1);
    assert_eq!(install.fixes.number(MODEL_SETTINGS).await?, 1);
    let tables = all_rows(&install).await?;
    let names: Vec<_> = tables.iter().map(|(name, _)| name.as_str()).collect();
    for expected in ["secrets.credentials", "agent.model_settings"] {
        assert!(names.contains(&expected), "{expected} is not in {names:?}");
    }
    let rows: Vec<_> = tables.into_iter().map(|(_, rows)| rows).collect();
    let [setting, bytes] = key_and_bytes(&encryption_key())?;
    assert_no_secret(&rows, &[KEY, &setting, &bytes], "the table");

    // The value is there, and Fixes opens it: the endpoint gets the key that no row shows.
    let tested = test(&mut ada, &endpoint.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = endpoint.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {KEY}"))]);

    // With the same nonce, AES-GCM gives the same bytes for the same key, which shows the key to an attacker.
    let first = credential_values(&install).await?;
    let again = save(&mut ada, &endpoint.address(), MODEL, Some(KEY)).await?;
    assert_eq!(again.status, 200, "{again:?}");
    assert_eq!(install.fixes.number(CREDENTIALS).await?, 1);
    let second = credential_values(&install).await?;
    assert!(
        first != second,
        "two saves of one key gave the same encrypted value"
    );
    end(install, &[&ada], &[ADA]).await
}

/// AC2: each answer says who saved the key and when, and no answer has the key.
#[tokio::test]
async fn container_each_answer_names_who_saved_the_key_and_never_the_key() -> TestResult {
    let install = install("model_read", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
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
    }});
    assert_eq!(saved_body, expected, "exactly these fields, so no key");
    assert!(saved_at.ends_with('Z'), "{saved_at} is not in UTC");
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
