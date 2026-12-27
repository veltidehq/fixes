//! `serve` never migrates: it stops when the migrations of the database are not exactly its own.

use super::own_migrations;
use crate::TestResult;
use crate::running_fixes::{Fixes, refusal_of};

const KEEP: &str = "CREATE TABLE public.kept_migrations AS SELECT * FROM _sqlx_migrations";
const PUT_BACK: &str = "INSERT INTO _sqlx_migrations SELECT * FROM public.kept_migrations";

#[tokio::test]
async fn container_serve_stops_when_the_migrations_are_not_its_own() -> TestResult {
    let mut fixes = Fixes::start("migration_check", None).await?;
    let last = own_migrations().into_iter().max().ok_or("no migration")?;
    let later = last + 1;
    sqlx::raw_sql(KEEP).execute(&fixes.database).await?;
    // What happened, the statement that makes it so, what the cause must name, and if `migrate` must stop with it too.
    let cases = [
        (
            "`serve` of a new version before its `migrate`",
            format!("DELETE FROM _sqlx_migrations WHERE version = {last}"),
            format!("migration {last}"),
            false,
        ),
        (
            "the first migration, which somebody changed",
            "UPDATE _sqlx_migrations SET checksum = '\\x00' WHERE version = 1".to_owned(),
            "migration 1 ".to_owned(),
            true,
        ),
        (
            "a later migration, which somebody changed",
            "UPDATE _sqlx_migrations SET checksum = '\\x00' WHERE version = 2".to_owned(),
            "migration 2 ".to_owned(),
            true,
        ),
        (
            "an older version after an upgrade",
            format!(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
                 VALUES ({later}, 'of a later version', true, '\\x00', 0)"
            ),
            // The documentation says: restore the backup.
            format!("migration {later} was previously applied but is missing"),
            true,
        ),
        (
            "no table of migrations",
            "ALTER TABLE _sqlx_migrations RENAME TO put_away".to_owned(),
            "_sqlx_migrations".to_owned(),
            false,
        ),
    ];
    for (case, change, names, stops_migrate) in &cases {
        let changed = sqlx::raw_sql(sqlx::AssertSqlSafe(change.clone()));
        changed.execute(&fixes.database).await?;
        let cause = fixes.start_again_refused(&[]).await?;
        assert!(cause.contains(names.as_str()), "{case}: {cause}");
        if *stops_migrate {
            let cause = refusal_of(&fixes.made.migrate().await?)?;
            assert!(cause.contains(names.as_str()), "migrate, {case}: {cause}");
        }
        let undo =
            "ALTER TABLE IF EXISTS put_away RENAME TO _sqlx_migrations; TRUNCATE _sqlx_migrations";
        sqlx::raw_sql(undo).execute(&fixes.database).await?;
        sqlx::raw_sql(PUT_BACK).execute(&fixes.database).await?;
    }
    // With its own migrations the program starts, so each stop above came from the one change.
    fixes.start_again_with(&[]).await?;
    fixes.stop().await?;
    Ok(())
}
