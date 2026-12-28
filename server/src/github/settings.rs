//! The connected App in PostgreSQL. `secrets` has its private key and its webhook secret.

use jiff::Timestamp;
use serde::Serialize;
use sqlx::{FromRow, Postgres, Transaction};

use super::{Error, Github};
use crate::access::audit::limits::{begin, in_time};
use crate::secrets::Credential;

/// What an Admin sees of the App.
#[derive(Debug, Serialize)]
pub struct Connection {
    pub address: String,
    pub app_name: String,
    pub app_url: String,
    pub owner: String,
    pub connected_at: String,
    pub connected_by: String,
    /// `false` after somebody replaced the encryption key.
    pub is_key_usable: bool,
}

#[derive(Debug, Serialize)]
pub struct GithubSettings {
    /// `None` before the first connection.
    pub connection: Option<Connection>,
}

/// NOTE: without `Debug`, because it has the private key.
pub struct UsableApp {
    pub id: u64,
    pub address: String,
    pub private_key: String,
}

#[derive(FromRow)]
struct Row {
    address: String,
    name: String,
    url: String,
    owner: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    connected_at: Timestamp,
    connected_by_name: String,
}

pub async fn read(github: &Github) -> Result<GithubSettings, Error> {
    in_time(async {
        // One snapshot, so that the App and the key are from the same connection.
        let start = "BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY";
        let mut transaction = begin(&github.pool, start).await?;
        let connection = read_in(github, &mut transaction).await?;
        Ok(GithubSettings { connection })
    })
    .await?
}

pub async fn read_in(
    github: &Github,
    transaction: &mut Transaction<'_, Postgres>,
) -> Result<Option<Connection>, Error> {
    let app: Option<Row> = sqlx::query_as(
        "SELECT address, name, url, owner, connected_at, connected_by_name FROM github.app",
    )
    .fetch_optional(&mut **transaction)
    .await?;
    let Some(app) = app else {
        return Ok(None);
    };
    let secrets = &github.secrets;
    let is_key_usable = secrets
        .is_usable(transaction, Credential::GithubPrivateKey, &app.address)
        .await?;
    Ok(Some(Connection {
        address: app.address,
        app_name: app.name,
        app_url: app.url,
        owner: app.owner,
        connected_at: format!("{:.6}", app.connected_at),
        connected_by: app.connected_by_name,
        is_key_usable,
    }))
}

/// The App with its private key.
pub async fn usable_app(github: &Github) -> Result<UsableApp, Error> {
    in_time(async {
        let start = "BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY";
        let mut transaction = begin(&github.pool, start).await?;
        let app: Option<(i64, String)> = sqlx::query_as("SELECT app_id, address FROM github.app")
            .fetch_optional(&mut *transaction)
            .await?;
        let (id, address) = app.ok_or(Error::NotConnected)?;
        let credential = Credential::GithubPrivateKey;
        let secrets = &github.secrets;
        let private_key = secrets
            .open(&mut transaction, credential, &address)
            .await?
            .ok_or(Error::NotConnected)?;
        Ok(UsableApp {
            id: id.cast_unsigned(),
            address,
            private_key,
        })
    })
    .await?
}
