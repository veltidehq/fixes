//! A database whose encoding cannot keep each name: `migrate` refuses it before the first table.

use super::rows_of_each_table;
use crate::TestResult;
use crate::running_fixes::Database;

/// A PostgreSQL server with the locale C gives this encoding to a database that names none.
#[tokio::test]
async fn container_migrate_refuses_a_database_without_utf8() -> TestResult {
    let options = "TEMPLATE template0 ENCODING 'SQL_ASCII' LOCALE_PROVIDER libc LOCALE 'C'";
    let made = Database::create_with("refused_encoding", options).await?;
    let cause = made.refusal_of(&made.migrate().await?)?;
    assert!(cause.contains("SQL_ASCII"), "{cause}");
    assert!(cause.contains("UTF8"), "{cause}");
    let tables = rows_of_each_table(&made.superuser).await?;
    assert!(tables.is_empty(), "{tables:?}");
    made.remove().await
}
