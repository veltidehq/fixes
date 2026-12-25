//! The upgrade of an install that already has entries in the audit record.

use sqlx::Connection;

use crate::people_access::end;
use crate::{TestResult, install};

const BEFORE: [&str; 3] = [
    include_str!("../../migrations/0001_access_schema.sql"),
    include_str!("../../migrations/0002_people_and_sessions.sql"),
    include_str!("../../migrations/0003_audit_entries.sql"),
];
const UPGRADE: &str = include_str!("../../migrations/0004_model_settings.sql");
const ENTRIES: &str = "SELECT row_to_json(entry)::text FROM access.audit_entries AS entry";

#[tokio::test]
async fn container_an_upgrade_keeps_the_entries_and_their_protection() -> TestResult {
    let install = install("model_upgrade", "ada@example.com").await?;
    // The end of the test takes everything back, because nothing commits.
    let mut old = install.fixes.database.begin().await?;
    sqlx::raw_sql("DROP SCHEMA access, agent, secrets CASCADE")
        .execute(&mut *old)
        .await?;
    for migration in BEFORE {
        sqlx::raw_sql(migration).execute(&mut *old).await?;
    }
    let entry = "INSERT INTO access.audit_entries
             (id, action, person_id, person_name, subject_id, subject_name, subject_email)
         VALUES (gen_random_uuid(), 'role_given', gen_random_uuid(), 'Ada Lovelace',
             gen_random_uuid(), 'Grace Hopper', 'grace@example.com')";
    sqlx::query(entry).execute(&mut *old).await?;
    let before: Vec<String> = sqlx::query_scalar(ENTRIES).fetch_all(&mut *old).await?;
    assert_eq!(before.len(), 1);

    sqlx::raw_sql(UPGRADE).execute(&mut *old).await?;
    for statement in [
        "UPDATE access.audit_entries SET subject_id = NULL, subject_name = NULL, subject_email = NULL",
        "DELETE FROM access.audit_entries",
        "TRUNCATE access.audit_entries",
    ] {
        // A refusal ends only the inner transaction.
        let mut attempt = old.begin().await?;
        let refused = sqlx::query(statement).execute(&mut *attempt).await;
        let code = match &refused {
            Err(sqlx::Error::Database(error)) => error.code().map(String::from),
            _ => None,
        };
        assert_eq!(code.as_deref(), Some("42501"), "{statement}: {refused:?}");
        attempt.rollback().await?;
    }
    let after: Vec<String> = sqlx::query_scalar(ENTRIES).fetch_all(&mut *old).await?;
    assert_eq!(after, before);
    old.rollback().await?;
    end(install, &[], &[]).await
}
