//! The database at the start: its settings, the migrations, and the two users of an install on Kubernetes.

use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use sqlx::migrate::{Migrate, MigrateError};
use sqlx::postgres::{PgConnectOptions, PgConnection, PgPool, PgPoolOptions};
use sqlx::{ConnectOptions, Connection};
use tokio::time::timeout;

pub const ADDRESS: &str = "DATABASE_URL";
/// Only `migrate` reads it, and only for the name of the user of `serve`.
pub const SERVER_ADDRESS: &str = "FIXES_SERVER_DATABASE_URL";

const START_LIMIT: Duration = Duration::from_secs(5);
/// The table of sqlx, in the first schema of the search path.
const MIGRATIONS: &str = "_sqlx_migrations";

/// The parameters that sqlx knows. It drops any other one, so a misspelt `sslmode` would switch TLS off.
const PARAMETERS: [&str; 18] = [
    "application_name",
    "dbname",
    "host",
    "hostaddr",
    "options",
    "password",
    "port",
    "ssl-ca",
    "ssl-cert",
    "ssl-key",
    "ssl-mode",
    "ssl-root-cert",
    "sslcert",
    "sslkey",
    "sslmode",
    "sslrootcert",
    "statement-cache-capacity",
    "user",
];

/// Reads the address in the setting `name`. The messages never have its value, because it can hold a password.
pub fn address(name: &str, setting: impl Fn(&str) -> Option<String>) -> Result<PgConnectOptions> {
    let address = setting(name)
        .filter(|url| !url.is_empty())
        .with_context(|| format!("{name} is missing"))?;
    ensure!(
        address.starts_with("postgres://") || address.starts_with("postgresql://"),
        "{name} does not start with postgres:// or postgresql://"
    );
    let parameters = address.split_once('?').map_or("", |(_, query)| query);
    ensure!(
        parameters
            .split('&')
            .filter_map(|parameter| parameter.split('=').next())
            .all(|name| name.is_empty() || PARAMETERS.contains(&name)),
        "{name} has an unknown parameter"
    );
    address
        .parse()
        .map_err(|_| anyhow!("{name} is not a valid PostgreSQL address"))
}

/// The start without a command: one user owns the tables and runs the server.
pub async fn migrate_and_open(options: PgConnectOptions) -> Result<PgPool> {
    let mut connection = connect(&options).await?;
    apply_migrations(&mut connection).await?;
    connection.close().await?;
    Ok(PgPoolOptions::new().connect_lazy_with(options))
}

/// The command `migrate`: applies the migrations as the owner, and gives `server_user` its rights.
pub async fn migrate(owner: PgConnectOptions, server_user: &str) -> Result<()> {
    let mut connection = connect(&owner).await?;
    // First, so that a wrong Secret changes nothing.
    let is_there = sqlx::query_scalar("SELECT EXISTS (SELECT FROM pg_roles WHERE rolname = $1)");
    let is_there: bool = is_there
        .bind(server_user)
        .fetch_one(&mut connection)
        .await
        .context("cannot look for the database user in FIXES_SERVER_DATABASE_URL")?;
    ensure!(
        is_there,
        "the database user in {SERVER_ADDRESS} does not exist; make it first"
    );
    ensure!(
        !can_change_the_audit_record(&mut connection, Some(server_user)).await?,
        "the database user in {SERVER_ADDRESS} can change the audit record, because it is or can become an owner or a \
         superuser; name a second user that owns nothing"
    );
    apply_migrations(&mut connection).await?;
    give_rights(&mut connection, server_user)
        .await
        .with_context(|| format!("cannot give the user in {SERVER_ADDRESS} its rights"))?;
    connection.close().await?;
    Ok(())
}

/// The command `serve`: opens the database, and refuses a user or migrations with which it must not run.
pub async fn open(options: PgConnectOptions) -> Result<PgPool> {
    let mut connection = connect(&options).await?;
    ensure!(
        !can_change_the_audit_record(&mut connection, None).await?,
        "the database user in {ADDRESS} can change the audit record, because it is or can become an owner or a \
         superuser; `serve` needs the second user, which owns nothing"
    );
    check_migrations(&mut connection).await?;
    connection.close().await?;
    Ok(PgPoolOptions::new().connect_lazy_with(options))
}

/// One direct connection comes first: a pool reports a refused connection or a wrong password only as a timeout.
async fn connect(options: &PgConnectOptions) -> Result<PgConnection> {
    timeout(START_LIMIT, options.connect())
        .await
        .map_err(|_| anyhow!("no answer in {} s", START_LIMIT.as_secs()))
        .and_then(|connected| connected.map_err(|error| anyhow!("{error}")))
        .context("cannot connect to the database")
}

async fn apply_migrations(connection: &mut PgConnection) -> Result<()> {
    check_encoding(connection).await?;
    // Without a time limit, because a migration of much data can take long.
    tracing::info!("database migrations start");
    sqlx::migrate!()
        .run(connection)
        .await
        .context("cannot apply the database migrations")?;
    tracing::info!("database migrations are applied");
    Ok(())
}

/// NOTE: the search for people uses the collation `pg_c_utf8`, which PostgreSQL has only with this encoding.
async fn check_encoding(connection: &mut PgConnection) -> Result<()> {
    let encoding: String = sqlx::query_scalar("SHOW server_encoding")
        .fetch_one(connection)
        .await
        .context("cannot read the encoding of the database")?;
    ensure!(
        encoding == "UTF8",
        "the database has the encoding {encoding}, and Fixes needs UTF8; make a new database with ENCODING 'UTF8'"
    );
    Ok(())
}

/// `migrate` names the user of `serve`. `None` is the user of the connection.
async fn can_change_the_audit_record(
    connection: &mut PgConnection,
    server_user: Option<&str>,
) -> Result<bool> {
    sqlx::query_scalar(include_str!("can_change_the_audit_record.sql"))
        .bind(server_user)
        .fetch_one(connection)
        .await
        .context("cannot check the rights of the database user")
}

async fn give_rights(connection: &mut PgConnection, server_user: &str) -> sqlx::Result<()> {
    let mut transaction = connection.begin().await?;
    // `DO` takes no parameters, so the name goes through a setting that ends with the transaction.
    sqlx::query("SELECT set_config('fixes.server_user', $1, true)")
        .bind(server_user)
        .execute(&mut *transaction)
        .await?;
    sqlx::raw_sql(include_str!("server_user.sql"))
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await
}

/// NOTE: not `Migrator::run`, because it asks for a new table first, and the user of `serve` must not make one.
async fn check_migrations(connection: &mut PgConnection) -> Result<()> {
    let applied = connection
        .list_applied_migrations(MIGRATIONS)
        .await
        .context("cannot read the applied migrations; run `migrate` first")?;
    let own = sqlx::migrate!();
    if let Some(later) = applied
        .iter()
        .find(|applied| !own.version_exists(applied.version))
    {
        return Err(MigrateError::VersionMissing(later.version).into());
    }
    for migration in own.iter() {
        let version = migration.version;
        let found = applied.iter().find(|applied| applied.version == version);
        let found = found.with_context(|| {
            format!("migration {version} is not in the database; run `migrate` first")
        })?;
        if found.checksum != migration.checksum {
            return Err(MigrateError::VersionMismatch(version).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Each migration and the SHA-384 of its file. A new migration adds a row.
    /// NOTE: never change a row. An install that has the migration refuses the changed file and does not start.
    const RELEASED: [(i64, &str); 7] = [
        (
            1,
            "2f421abdf884dbbca9640c154957dc581184f4383d3bc062ffcdee4de0cc4d49ea1efe443c7ee616f1fa56b5e1468805",
        ),
        (
            2,
            "ef3b43d40fbcf59da3e2813afd33c22ca7bad9cef1654fa83640eee8871a5d74aa5b9a60bf67b7353ed8d204328b3e3e",
        ),
        (
            3,
            "9ce0aefe0439f2d51c08f8939031462770ca9459fb2485805732c5192adb438db60f540ad391e743cd658b97c1e2a46e",
        ),
        (
            4,
            "09deabe2dce66d78055f18d75992411d6ccdc0028468a88172605262c45a2ec01a45cc71e52bf9e350c61dfe9bb93fc4",
        ),
        (
            5,
            "2c8d549cd0fce1d55c68feb3cf7f83ff65509c7b087b1532f217f75684b28f6ef998eed351093c0602427d50bea3c345",
        ),
        (
            6,
            "3c44132901358d918c06c7e973926ec0a04f95f494aaaf3b9ba655d9adfde7d4fd1c82e3e398bdad588519c7378491e1",
        ),
        (
            7,
            "cfaa5a7d500e2b5f1b268d7972b5e207788ba3ed60b98ab3d7f6f6910170a64a883d533ebbc0739c27599944ef9a0fb2",
        ),
    ];

    #[test]
    fn a_released_migration_never_changes() {
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let migrations: Vec<(i64, String)> = sqlx::migrate!()
            .iter()
            .map(|one| (one.version, hex(&one.checksum)))
            .collect();
        let released = RELEASED.map(|(version, checksum)| (version, checksum.to_owned()));
        assert_eq!(migrations, released);
    }
}
