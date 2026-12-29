//! The credentials of Fixes. Only this module encrypts and decrypts them.

mod address;
pub mod client;
mod encryption;

#[cfg(test)]
mod tests;

use std::fmt;

use jiff::Timestamp;
use sqlx::{FromRow, Postgres, Transaction};

use crate::access::actor::Actor;
use crate::access::audit::{self, Action, Subject};
pub use address::{has_only_a_path, is_protected};
use encryption::EncryptionKey;

#[derive(Debug)]
pub enum Error {
    /// A setting that is missing or not usable. It never has the value.
    Setting {
        name: &'static str,
        problem: &'static str,
    },
    Encryption,
    /// NOTE: its text can have data, so a caller logs only the code of PostgreSQL.
    Database(sqlx::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting { name, problem } => write!(formatter, "{name} {problem}"),
            Self::Encryption => formatter.write_str("the encryption failed"),
            Self::Database(_) => formatter.write_str("the database refused a credential"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// Each credential that Fixes can keep.
#[derive(Clone, Copy, Debug)]
pub enum Credential {
    ModelKey,
    /// Signs as the GitHub App. It goes to no address.
    GithubPrivateKey,
    /// Proves that a webhook is from GitHub. It goes to no address.
    GithubWebhookSecret,
}

impl Credential {
    fn name(self) -> &'static str {
        match self {
            Self::ModelKey => "model_key",
            Self::GithubPrivateKey => "github_private_key",
            Self::GithubWebhookSecret => "github_webhook_secret",
        }
    }

    /// The entry of a new value in the audit record.
    fn saved(self) -> Action {
        match self {
            Self::ModelKey => Action::ModelKeySaved,
            Self::GithubPrivateKey => Action::GithubPrivateKeySaved,
            Self::GithubWebhookSecret => Action::GithubWebhookSecretSaved,
        }
    }
}

/// Who saved a credential, and when.
#[derive(FromRow)]
pub struct Saved {
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub at: Timestamp,
    /// The name of the person at that time.
    pub by: String,
}

/// Saves, describes and opens credentials. `main.rs` makes the only one.
#[derive(Clone)]
pub struct Secrets {
    key: EncryptionKey,
}

impl Secrets {
    pub fn read(setting: impl Fn(&str) -> Option<String>) -> Result<Self, Error> {
        let key = EncryptionKey::read(setting)?;
        Ok(Self { key })
    }

    /// Replaces the value, and writes the entry of the audit record. After an error, the caller must not commit.
    pub async fn save(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        credential: Credential,
        address: &str,
        value: &str,
        actor: &Actor,
    ) -> Result<(), Error> {
        let encrypted = self.key.seal(credential, address, value)?;
        sqlx::query(
            "INSERT INTO secrets.credentials (name, address, encrypted_value, saved_by_id, saved_by_name)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (name) DO UPDATE
             SET address = excluded.address, encrypted_value = excluded.encrypted_value,
                 saved_at = excluded.saved_at, saved_by_id = excluded.saved_by_id,
                 saved_by_name = excluded.saved_by_name",
        )
        .bind(credential.name())
        .bind(address)
        .bind(encrypted)
        .bind(actor.id)
        .bind(&actor.name)
        .execute(&mut **transaction)
        .await?;
        audit::record(transaction, credential.saved(), actor.id, Subject::Install).await?;
        Ok(())
    }

    /// Says who saved the credential and when. It never gives the value.
    pub async fn saved(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        credential: Credential,
    ) -> Result<Option<Saved>, Error> {
        let saved = sqlx::query_as(
            "SELECT saved_at AS at, saved_by_name AS by FROM secrets.credentials WHERE name = $1",
        )
        .bind(credential.name())
        .fetch_optional(&mut **transaction)
        .await?;
        Ok(saved)
    }

    /// The value for exactly this address. `None` when nobody saved one for it, or when it does not open.
    pub async fn open(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        credential: Credential,
        address: &str,
    ) -> Result<Option<String>, Error> {
        let Some(encrypted) = encrypted_value(transaction, credential, address).await? else {
            return Ok(None);
        };
        let value = self.key.open(credential, address, &encrypted);
        if value.is_none() {
            tracing::warn!(
                credential = credential.name(),
                "a saved credential does not open: the encryption key or the row is another one"
            );
        }
        Ok(value)
    }

    /// Says whether `open` would give a value. No warning, because nobody needs the value now.
    pub async fn is_usable(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        credential: Credential,
        address: &str,
    ) -> Result<bool, Error> {
        let encrypted = encrypted_value(transaction, credential, address).await?;
        Ok(encrypted.is_some_and(|value| self.key.open(credential, address, &value).is_some()))
    }
}

async fn encrypted_value(
    transaction: &mut Transaction<'_, Postgres>,
    credential: Credential,
    address: &str,
) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT encrypted_value FROM secrets.credentials WHERE name = $1 AND address = $2",
    )
    .bind(credential.name())
    .bind(address)
    .fetch_optional(&mut **transaction)
    .await
}
