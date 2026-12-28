//! Each change of the model settings has its entries, and nobody changes them later.

use serde_json::{Value, json};
use sqlx::AssertSqlSafe;

use super::endpoint::{Behaviour, Endpoint};
use super::{KEY, LATER_KEY, MODEL, key_needed, outcome, passed, save, test};
use crate::audit_record::protected::{attempt, rows, run};
use crate::audit_record::{ENTRIES, EXPORT};
use crate::people_access::{end, refusal, signed_in};
use crate::{ADA, Install, TestResult, install};

const CHANGED: &str = "model_changed";
const KEY_SAVED: &str = "model_key_saved";
const TABLE: &str = "access.audit_entries";
const COPY: &str = "access.entries_without_protection";
const WITHOUT_SUBJECT: &str = "SELECT count(*) FROM access.audit_entries
     WHERE subject_id IS NULL AND subject_name IS NULL AND subject_email IS NULL";

/// The action and the person of an entry, and the three values of the changed person.
type Entry = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// A save: its name, the address, the model, the key, and the actions of the entries that it writes.
type Step<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a [&'a str]);

/// Each entry, the oldest first.
async fn entries(install: &Install) -> TestResult<Vec<Entry>> {
    let all =
        "SELECT action, person_id::text, person_name, subject_id::text, subject_name, subject_email
         FROM access.audit_entries ORDER BY created_at, id";
    Ok(sqlx::query_as(all)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// The actions of the entries after the first `seen`, in the order of the alphabet. Each is of Ada, without a changed person.
async fn new_actions(install: &Install, seen: &mut usize, ada_id: &str) -> TestResult<Vec<String>> {
    let all = entries(install).await?;
    let mut actions = Vec::new();
    for (action, person_id, person_name, subject_id, subject_name, subject_email) in &all[*seen..] {
        assert_eq!((&**person_id, &**person_name), (ada_id, "Ada Lovelace"));
        let subject = (subject_id, subject_name, subject_email);
        assert_eq!(subject, (&None, &None, &None), "{action}");
        actions.push(action.clone());
    }
    *seen = all.len();
    actions.sort_unstable();
    Ok(actions)
}

#[tokio::test]
async fn container_each_change_of_the_model_settings_has_its_entries() -> TestResult {
    let install = install("model_audit", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let (address, other_address) = (first.address(), other.address());
    let with_spaces = format!(" {address}/ ");
    let mut seen = entries(&install).await?.len();
    assert_eq!(seen, 1, "the first Admin");

    // Each save, and the entries that it writes. No change, no entry.
    let steps: [Step; 9] = [
        (
            "the first save",
            &address,
            MODEL,
            Some(KEY),
            &[CHANGED, KEY_SAVED],
        ),
        ("the same values", &address, MODEL, None, &[]),
        (
            "the same values with spaces",
            &with_spaces,
            " team-model-high ",
            None,
            &[],
        ),
        (
            "another model",
            &address,
            "team-model-low",
            None,
            &[CHANGED],
        ),
        (
            "another key",
            &address,
            "team-model-low",
            Some(LATER_KEY),
            &[KEY_SAVED],
        ),
        (
            "the same key again",
            &address,
            "team-model-low",
            Some(LATER_KEY),
            &[KEY_SAVED],
        ),
        (
            "another address",
            &other_address,
            "team-model-low",
            Some(KEY),
            &[CHANGED, KEY_SAVED],
        ),
        (
            "another model and key",
            &other_address,
            MODEL,
            Some(LATER_KEY),
            &[CHANGED, KEY_SAVED],
        ),
        (
            "the same values at the end",
            &other_address,
            MODEL,
            None,
            &[],
        ),
    ];
    let mut expected_total = Vec::new();
    for (step, address, model, key, expected) in steps {
        let saved = save(&mut ada, address, model, key).await?;
        assert_eq!(saved.status, 200, "{step}: {saved:?}");
        assert_eq!(
            new_actions(&install, &mut seen, &ada_id).await?,
            expected,
            "{step}"
        );
        expected_total.extend(expected.iter().map(|action| (*action).to_owned()));
    }

    // A refused save and each test write nothing.
    let refused = save(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let refused = save(&mut ada, "http://model.example/v1", MODEL, Some(KEY)).await?;
    assert_eq!(refusal(&refused), (400, "address_not_permitted".to_owned()));
    let tested = test(&mut ada, &other_address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    other.set(Behaviour::Status(401));
    let tested = test(&mut ada, &other_address, "another-model", Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, Some("key_refused".to_owned()));
    assert_eq!(
        new_actions(&install, &mut seen, &ada_id).await?,
        [] as [&str; 0]
    );

    // The list gives these entries with `subject: null`, and the filter knows both actions.
    let list = ada
        .get(&format!("{ENTRIES}?action={CHANGED},{KEY_SAVED}"))
        .await?;
    assert_eq!(list.status, 200, "{list:?}");
    let list = list.json()?;
    let listed = list["audit_entries"].as_array().ok_or("no audit_entries")?;
    let person = json!({"id": ada_id, "name": "Ada Lovelace", "email": "ada@example.com"});
    let mut actions = Vec::new();
    for entry in listed {
        assert_eq!(
            (&entry["person"], &entry["subject"]),
            (&person, &Value::Null)
        );
        actions.push(entry["action"].as_str().unwrap_or_default().to_owned());
    }
    actions.sort_unstable();
    expected_total.sort_unstable();
    assert_eq!(expected_total.len(), 9);
    assert_eq!(actions, expected_total);

    // In the file, each cell of the object, the Run and the Project is empty.
    let file = ada.get(&format!("{EXPORT}?action={KEY_SAVED}")).await?;
    assert_eq!(file.status, 200, "{file:?}");
    let of_the_key: Vec<_> = file
        .body
        .lines()
        .filter(|row| row.contains(KEY_SAVED))
        .collect();
    assert_eq!(of_the_key.len(), 5, "{}", file.body);
    for row in of_the_key {
        assert!(
            row.ends_with(r#""ada@example.com","","","","","","","""#),
            "{row}"
        );
    }
    end(install, &[&ada], &[ADA]).await
}

/// The upgrade makes the changed person optional. The protection of the entries stays, and half a person is refused.
#[tokio::test]
async fn container_the_database_refuses_to_change_an_entry_without_a_subject() -> TestResult {
    let install = install("model_audit_protected", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let saved = save(&mut ada, &endpoint.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let entries = rows(&install, TABLE).await?;
    assert_eq!(entries.len(), 3, "the first Admin and the two of the save");
    assert_eq!(install.fixes.number(WITHOUT_SUBJECT).await?, 2);
    let texts = |rows: &[(String, String)]| -> Vec<String> {
        rows.iter().map(|(text, _)| text.clone()).collect()
    };

    for statement in [
        "UPDATE access.audit_entries SET subject_kind = 'person', subject_id = person_id, subject_name = 'Mallory'
         WHERE subject_id IS NULL",
        "UPDATE access.audit_entries SET action = 'role_given' WHERE action LIKE 'model_%'",
        "DELETE FROM access.audit_entries WHERE subject_id IS NULL",
        "TRUNCATE access.audit_entries",
    ] {
        for is_replica in [false, true] {
            let case = format!("{statement} (replica: {is_replica})");
            // The statement changes a copy, so a refusal below is not a mistake in the statement.
            let copy = format!("CREATE TABLE {COPY} (LIKE {TABLE} INCLUDING ALL)");
            run(&install, copy).await?;
            run(
                &install,
                format!("INSERT INTO {COPY} SELECT * FROM {TABLE}"),
            )
            .await?;
            attempt(&install, &statement.replace(TABLE, COPY), is_replica).await??;
            assert_ne!(
                texts(&rows(&install, COPY).await?),
                texts(&entries),
                "{case}"
            );
            run(&install, format!("DROP TABLE {COPY}")).await?;

            let refused = attempt(&install, statement, is_replica).await?;
            let code = match &refused {
                Err(sqlx::Error::Database(error)) => error.code().map(String::from),
                _ => None,
            };
            assert_eq!(code.as_deref(), Some("42501"), "{case}: {refused:?}");
            assert_eq!(rows(&install, TABLE).await?, entries, "{case}");
        }
    }

    // An entry has a whole changed person or none: the database refuses a half one.
    for (case, columns, values) in [
        ("an ID without a name", "subject_id", "gen_random_uuid()"),
        ("a name without an ID", "subject_name", "'Mallory'"),
        (
            "an address without a person",
            "subject_email",
            "'mallory@example.com'",
        ),
    ] {
        let half = format!(
            "INSERT INTO {TABLE} (id, action, person_id, person_name, {columns})
             VALUES (gen_random_uuid(), 'model_changed', gen_random_uuid(), 'Mallory', {values})"
        );
        let refused = sqlx::query(AssertSqlSafe(half))
            .execute(&install.fixes.database)
            .await;
        let code = match &refused {
            Err(sqlx::Error::Database(error)) => error.code().map(String::from),
            _ => None,
        };
        assert_eq!(code.as_deref(), Some("23514"), "{case}: {refused:?}");
    }
    assert_eq!(rows(&install, TABLE).await?, entries);
    end(install, &[&ada], &[ADA]).await
}
