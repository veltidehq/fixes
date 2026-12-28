//! A migration that the database refuses: `migrate` names it, takes it back, and goes on after the repair.

use sqlx::{Connection, PgConnection};

use super::{applied, is_kept, own_migrations, rows_of_each_table};
use crate::TestResult;
use crate::running_fixes::{Database, ended_well};

/// An install of the version with three migrations, with one person and one entry.
const OLD_ROWS: [&str; 2] = [
    "INSERT INTO access.people (id, issuer, subject, name, email, is_admin)
     VALUES (gen_random_uuid(), 'https://accounts.example', 'subject-of-ada', 'Ada Lovelace',
         'ada@example.com', true)",
    "INSERT INTO access.audit_entries
         (id, action, person_id, person_name, subject_id, subject_name, subject_email)
     VALUES (gen_random_uuid(), 'role_given', gen_random_uuid(), 'Ada Lovelace',
         gen_random_uuid(), 'Grace Hopper', 'grace@example.com')",
];

#[tokio::test]
async fn container_a_failed_migration_stops_with_its_number_and_changes_nothing() -> TestResult {
    let made = Database::create("failed_migration").await?;
    let mut owner = PgConnection::connect(&made.owner_url).await?;
    sqlx::migrate!().run_to(3, &mut owner).await?;
    for row in OLD_ROWS {
        sqlx::query(row).execute(&mut owner).await?;
    }
    // Migration 4 makes the schema `secrets` first and `agent` later. So its first statements ran when this one stops it.
    sqlx::query("CREATE SCHEMA agent")
        .execute(&mut owner)
        .await?;
    let before = rows_of_each_table(&made.superuser).await?;
    assert_eq!(before.len(), 3, "{before:?}");

    // A container that fails starts again, so the second try must say the same and change nothing either.
    for attempt in 1..=2 {
        let cause = made.refusal_of(&made.migrate().await?)?;
        assert!(cause.contains("migration 4"), "{attempt}: {cause}");
        let names_the_cause = cause.contains(r#"schema "agent" already exists"#);
        assert!(names_the_cause, "{attempt}: {cause}");
        assert_eq!(applied(&made.superuser).await?, [1, 2, 3], "{attempt}");
        let schemas = "SELECT count(*) FROM pg_namespace WHERE nspname = 'secrets'";
        let schemas: i64 = sqlx::query_scalar(schemas)
            .fetch_one(&made.superuser)
            .await?;
        assert_eq!(schemas, 0, "{attempt}: the migration left its first schema");
        assert_eq!(rows_of_each_table(&made.superuser).await?, before);
    }

    // The repair of the Admin. The next try goes on from the migration that failed.
    sqlx::query("DROP SCHEMA agent").execute(&mut owner).await?;
    owner.close().await?;
    ended_well(&made.migrate().await?)?;
    assert_eq!(applied(&made.superuser).await?, own_migrations());
    let after = rows_of_each_table(&made.superuser).await?;
    for (table, rows) in &before {
        let kept = after.get(table).ok_or("a table is away")?;
        assert_eq!(kept.len(), rows.len(), "{table}");
        let are_kept = rows.iter().all(|row| is_kept(row, kept));
        assert!(are_kept, "{table}: {rows:?} is not in {kept:?}");
    }
    made.remove().await
}
