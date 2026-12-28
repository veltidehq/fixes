//! The limits of the file: all entries that match or no file, and an answer in time.

use std::time::{Duration, Instant};

use super::{ENTRIES, EXPORT};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{contract, end, refusal, signed_in};
use crate::{ADA, TestResult, install};

/// The largest number of entries in one file.
const LIMIT: usize = 50_000;

#[tokio::test]
async fn container_too_many_entries_give_no_file() -> TestResult {
    let install = install("audit_limit", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    // With the entry of the sign-in: 50,000 times `role_given`, and one entry of each other action.
    let added = sqlx::query(
        "INSERT INTO access.audit_entries (id, created_at, action, person_id, person_name,
             subject_kind, subject_id, subject_name)
         SELECT gen_random_uuid(), timestamptz '2020-01-01T00:00:00Z' + number * interval '1 minute',
                CASE WHEN number = 0 THEN 'role_taken' ELSE 'role_given' END,
                $1::uuid, 'Ada Lovelace', 'person', gen_random_uuid(), 'Person ' || number
         FROM generate_series(0, $2) AS number",
    );
    let added = added.bind(&ada_id).bind(i32::try_from(LIMIT)?);
    let added = added
        .execute(&install.fixes.database)
        .await?
        .rows_affected();
    assert_eq!(usize::try_from(added)?, LIMIT + 1);

    // Exactly the limit: the file has each entry.
    let file = ada.get(&format!("{EXPORT}?action=role_given")).await?;
    assert_eq!(file.status, 200, "{}", file.status);
    assert_eq!(file.header("content-type"), Some("text/csv; charset=utf-8"));
    // No name of this test has a line break, so each row is one line. The first one is the header.
    assert_eq!(file.body.matches("\r\n").count(), LIMIT + 1);
    assert!(file.body.ends_with("\r\n"), "the last row is not whole");

    // One more: no file. Fixes never cuts it off.
    let operations = contract::read(contract::FILE)?;
    let is_export = |one: &&contract::Operation| (&*one.method, &*one.path) == ("GET", EXPORT);
    let export = operations.iter().find(is_export).ok_or("no export")?;
    for filter in ["?action=role_given,role_taken", ""] {
        let answer = ada.get(&format!("{EXPORT}{filter}")).await?;
        let refused = refusal(&answer);
        assert_eq!(refused, (400, "too_many_entries".to_owned()), "{filter}");
        assert_eq!(answer.header("content-disposition"), None, "{filter}");
        assert!(export.declares(refused.0, &refused.1));
    }
    // The list has pages, so it has no limit.
    let list = ada.get(ENTRIES).await?;
    assert_eq!(list.status, 200, "{}", list.status);
    let list = list.json()?;
    assert_eq!(list["audit_entries"].as_array().map(Vec::len), Some(25));
    assert!(list["next_cursor"].is_string());
    end(install, &[&ada], &[ADA]).await
}

/// A database that is down or silent: the page waits 5 s for the list and 15 s for the file.
// NOTE: the question here waits for a lock. No test proves that PostgreSQL also stops one that only calculates.
#[tokio::test]
async fn container_a_silent_database_gives_no_entries_and_no_file() -> TestResult {
    let install = install("audit_silent", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.audit_entries IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *other)
        .await?;
    for (path, seconds) in [(ENTRIES, 5), (EXPORT, 13)] {
        let start = Instant::now();
        let answer = ada.get(path).await?;
        assert_eq!(refusal(&answer), (503, "not_ready".to_owned()), "{path}");
        // PostgreSQL gave up in this time too. If it did not, each new try would keep one more connection.
        until_waiting(&install, |requests| requests == 0).await?;
        assert!(start.elapsed() < Duration::from_secs(seconds), "{path}");
    }
    // A file can need more time than one page of the list: this one waits 3 s for the lock and then comes.
    let file = ada.get(EXPORT);
    let give_the_lock_back = async {
        until_waiting(&install, |requests| requests == 1).await?;
        tokio::time::sleep(Duration::from_secs(3)).await;
        Ok(other.commit().await?)
    };
    let (file, ()) = tokio::try_join!(file, give_the_lock_back)?;
    assert_eq!(file.status, 200, "{file:?}");
    // The same questions get their answers now, so the lock was the cause.
    for path in [ENTRIES, EXPORT] {
        let answer = ada.get(path).await?;
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
    }
    end(install, &[&ada], &[ADA]).await
}
