//! The database refuses to change or delete an entry, also for a superuser, as the user of the Compose file is one.
//! Limit: a superuser can go around the protection, for example with `ALTER TABLE`. `database_users` has the server's user.

use sqlx::AssertSqlSafe;

use crate::people_access::{GRACE, change_role, end, signed_in};
use crate::{ADA, Install, TestResult, install};

const TABLE: &str = "access.audit_entries";
/// The same columns and rows without the protection, for the proof that a statement changes rows.
const COPY: &str = "access.entries_without_protection";

const CHANGES: [&str; 18] = [
    // One statement for each column, because a trigger can be for some columns only.
    "UPDATE access.audit_entries SET person_name = 'Mallory'",
    "UPDATE access.audit_entries SET id = gen_random_uuid()",
    "UPDATE access.audit_entries SET created_at = now()",
    "UPDATE access.audit_entries SET action = 'role_lost'",
    "UPDATE access.audit_entries SET person_id = gen_random_uuid()",
    "UPDATE access.audit_entries SET person_email = NULL",
    "UPDATE access.audit_entries SET subject_id = gen_random_uuid()",
    "UPDATE access.audit_entries SET subject_name = 'Mallory'",
    "UPDATE access.audit_entries SET subject_email = NULL",
    "UPDATE access.audit_entries SET run_id = gen_random_uuid()",
    "UPDATE access.audit_entries SET subject_kind = 'project'",
    "UPDATE access.audit_entries SET project_id = gen_random_uuid()",
    "UPDATE access.audit_entries SET project_name = 'Mallory'",
    "DELETE FROM access.audit_entries",
    "TRUNCATE access.audit_entries",
    "INSERT INTO access.audit_entries SELECT * FROM access.audit_entries
     ON CONFLICT (id) DO UPDATE SET person_name = 'Mallory'",
    "MERGE INTO access.audit_entries AS entry USING (SELECT 1) AS one ON true
     WHEN MATCHED THEN UPDATE SET person_name = 'Mallory'",
    "MERGE INTO access.audit_entries AS entry USING (SELECT 1) AS one ON true
     WHEN MATCHED THEN DELETE",
];

pub(crate) async fn run(install: &Install, statement: String) -> TestResult {
    let statement = sqlx::query(AssertSqlSafe(statement));
    statement.execute(&install.fixes.database).await?;
    Ok(())
}

/// Each row of a table, and the version of the row, which each write changes.
pub(crate) async fn rows(install: &Install, table: &str) -> TestResult<Vec<(String, String)>> {
    let rows =
        format!("SELECT row_to_json(entry)::text, xmin::text FROM {table} AS entry ORDER BY id");
    Ok(sqlx::query_as(AssertSqlSafe(rows))
        .fetch_all(&install.fixes.database)
        .await?)
}

/// Runs one statement as a superuser, in a transaction of its own.
pub(crate) async fn attempt(
    install: &Install,
    statement: &str,
    is_replica: bool,
) -> TestResult<Result<(), sqlx::Error>> {
    let mut transaction = install.fixes.database.begin().await?;
    if is_replica {
        // Switches the usual triggers off. Only a superuser can do it, and the user of the Compose file is one.
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *transaction)
            .await?;
    }
    let statement = sqlx::query(AssertSqlSafe(statement.to_owned()));
    if let Err(refusal) = statement.execute(&mut *transaction).await {
        return Ok(Err(refusal));
    }
    transaction.commit().await?;
    Ok(Ok(()))
}

#[tokio::test]
async fn container_the_database_refuses_to_change_an_entry() -> TestResult {
    let install = install("audit_protected", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    let entries = rows(&install, TABLE).await?;
    assert_eq!(entries.len(), 2, "the first Admin and the role of Grace");
    let texts = |rows: &[(String, String)]| -> Vec<String> {
        rows.iter().map(|(text, _)| text.clone()).collect()
    };

    for statement in CHANGES {
        for is_replica in [false, true] {
            let case = format!("{statement} (replica: {is_replica})");
            // The statement changes a copy, so a refusal below is not a mistake in the statement. The copy also has no
            // CHECK, because that one alone would refuse a change of one column.
            run(
                &install,
                format!("CREATE TABLE {COPY} (LIKE {TABLE} INCLUDING ALL EXCLUDING CONSTRAINTS)"),
            )
            .await?;
            run(
                &install,
                format!("INSERT INTO {COPY} SELECT * FROM {TABLE}"),
            )
            .await?;
            assert_eq!(texts(&rows(&install, COPY).await?), texts(&entries));
            attempt(&install, &statement.replace(TABLE, COPY), is_replica).await??;
            assert_ne!(
                texts(&rows(&install, COPY).await?),
                texts(&entries),
                "{case}"
            );
            run(&install, format!("DROP TABLE {COPY}")).await?;

            let refused = attempt(&install, statement, is_replica).await?;
            // The code of the trigger, because another error of PostgreSQL is not this refusal.
            let code = match &refused {
                Err(sqlx::Error::Database(error)) => error.code().map(String::from),
                _ => None,
            };
            assert_eq!(code.as_deref(), Some("42501"), "{case}: {refused:?}");
            assert_eq!(rows(&install, TABLE).await?, entries, "{case}");
        }
    }

    // A new entry still goes in, and the entries from before it stay as they were.
    let taken = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(taken.status, 200, "{taken:?}");
    let after = rows(&install, TABLE).await?;
    assert_eq!(after.len(), 3);
    assert!(entries.iter().all(|entry| after.contains(entry)));
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
