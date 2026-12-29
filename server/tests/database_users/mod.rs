//! The two database users of an install on Kubernetes: `migrate` gives the server's user its rights, and `serve` checks them.

mod failed_migration;
mod migration_check;
mod refused_encoding;
mod refused_users;
mod rights;
mod upgrade;
mod ways_around;

use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Connection, PgConnection};

use crate::TestResult;

/// The code of PostgreSQL for a statement that the rights of the user do not permit.
const NO_RIGHT: &str = "42501";
const NOT_A_SYSTEM_SCHEMA: &str = "schemaname NOT IN ('pg_catalog', 'information_schema')";

/// Runs one statement as the user of `url`, in a transaction of its own that changes nothing.
async fn attempt(url: &str, statement: &str) -> TestResult<Result<(), sqlx::Error>> {
    let mut connection = PgConnection::connect(url).await?;
    let mut transaction = connection.begin().await?;
    let statement = sqlx::query(AssertSqlSafe(statement.to_owned()));
    let result = statement.execute(&mut *transaction).await.map(|_| ());
    transaction.rollback().await?;
    connection.close().await?;
    Ok(result)
}

/// The code and the message of PostgreSQL for a statement that it refused.
fn refusal(result: &Result<(), sqlx::Error>) -> (Option<String>, String) {
    match result {
        Err(sqlx::Error::Database(error)) => {
            (error.code().map(String::from), error.message().to_owned())
        }
        other => (None, format!("{other:?}")),
    }
}

/// Each table of Fixes with its rows. The table of the migrations is not one of them.
async fn rows_of_each_table(database: &PgPool) -> TestResult<BTreeMap<String, Vec<Value>>> {
    let tables = format!(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE {NOT_A_SYSTEM_SCHEMA} AND tablename <> '_sqlx_migrations'"
    );
    let tables: Vec<String> = sqlx::query_scalar(AssertSqlSafe(tables))
        .fetch_all(database)
        .await?;
    let mut all = BTreeMap::new();
    for table in tables {
        let rows = format!(
            "SELECT coalesce(json_agg(row_to_json(one) ORDER BY one::text)::text, '[]') FROM {table} AS one"
        );
        let rows: String = sqlx::query_scalar(AssertSqlSafe(rows))
            .fetch_one(database)
            .await?;
        all.insert(table, serde_json::from_str(&rows)?);
    }
    Ok(all)
}

/// A row after an upgrade has each value of the row from before it. A new column is permitted.
fn is_kept(old: &Value, rows: &[Value]) -> bool {
    let old = old.as_object();
    rows.iter().any(|new| {
        old.is_some_and(|old| {
            old.iter()
                .all(|(column, value)| new.get(column) == Some(value))
        })
    })
}

/// The versions of the migrations that the database has, in their order.
async fn applied(database: &PgPool) -> TestResult<Vec<i64>> {
    let versions = "SELECT version FROM _sqlx_migrations ORDER BY version";
    Ok(sqlx::query_scalar(versions).fetch_all(database).await?)
}

/// The versions of the migrations of this program.
fn own_migrations() -> Vec<i64> {
    let migrations = sqlx::migrate!();
    migrations.iter().map(|one| one.version).collect()
}

/// The rights of the server's user on each table outside PostgreSQL itself, as `table: RIGHT,RIGHT`.
async fn table_rights(database: &PgPool, user: &str) -> TestResult<Vec<String>> {
    let rights = format!(
        "SELECT format('%I.%I: %s', schemaname, tablename, (
             SELECT coalesce(string_agg(one, ',' ORDER BY one), '')
             FROM unnest(ARRAY['DELETE', 'INSERT', 'REFERENCES', 'SELECT', 'TRIGGER', 'TRUNCATE', 'UPDATE']) AS one
             WHERE has_table_privilege($1, format('%I.%I', schemaname, tablename), one)))
         FROM pg_tables WHERE {NOT_A_SYSTEM_SCHEMA} ORDER BY 1"
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(rights))
        .bind(user)
        .fetch_all(database)
        .await?)
}
