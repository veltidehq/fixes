//! The settings of the model in PostgreSQL. `secrets` has the key.

use std::time::Duration;

use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use tokio::time::timeout;

use super::change::ModelChange;
use super::{Agent, Error};
use crate::access::audit::{self, Action, Actor};
use crate::secrets::Credential;

// The page waits 5 s for an answer, and the check of the session can need 2 s before this.
const ANSWER_LIMIT: Duration = Duration::from_secs(2);
// NOTE: PostgreSQL waits on for a lock after Fixes gave up, and that keeps a connection. So this limit ends first.
const LOCK_LIMIT: Duration = Duration::from_millis(1500);
const _: () = assert!(LOCK_LIMIT.as_millis() < ANSWER_LIMIT.as_millis());

/// What an Admin sees of the connection. The key stays in `secrets`.
#[derive(Debug, Serialize)]
pub struct Connection {
    pub address: String,
    pub model: String,
    pub key_saved_at: String,
    pub key_saved_by: String,
    /// `false` after somebody replaced the encryption key.
    pub is_key_usable: bool,
}

#[derive(Debug, Serialize)]
pub struct ModelSettings {
    /// `None` before the first save.
    pub connection: Option<Connection>,
}

pub async fn read(agent: &Agent) -> Result<ModelSettings, Error> {
    in_time(async {
        // One snapshot, so that the address and the key are from the same save.
        let start = "BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY";
        let mut transaction = begin(&agent.pool, start).await?;
        read_in(agent, &mut transaction).await
    })
    .await
}

/// Saves each part that is different, with its entry in the audit record. Gives the settings after the change.
pub async fn save(
    agent: &Agent,
    change: &ModelChange,
    actor: &Actor,
) -> Result<ModelSettings, Error> {
    let ModelChange {
        address,
        model,
        key,
        ..
    } = change;
    in_time(async {
        let mut transaction = begin(&agent.pool, "BEGIN").await?;
        // Two saves at the same time run one after the other, so the key always belongs to the saved address.
        sqlx::query("LOCK TABLE agent.model_settings IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *transaction)
            .await?;
        if !audit::is_still_admin(&mut transaction, actor.id).await? {
            return Err(Error::Forbidden);
        }
        match key {
            Some(key) => {
                let credential = Credential::ModelKey;
                let secrets = &agent.secrets;
                secrets
                    .save(&mut transaction, credential, address, key, actor)
                    .await?;
            }
            None => {
                open_key(agent, &mut transaction, address).await?;
            }
        }
        let changed = sqlx::query(
            "INSERT INTO agent.model_settings AS saved (address, model) VALUES ($1, $2)
             ON CONFLICT (is_only) DO UPDATE SET address = excluded.address, model = excluded.model
             WHERE (saved.address, saved.model) IS DISTINCT FROM (excluded.address, excluded.model)",
        )
        .bind(address)
        .bind(model)
        .execute(&mut *transaction)
        .await?;
        if changed.rows_affected() > 0 {
            audit::record(&mut transaction, Action::ModelChanged, actor.id, None).await?;
        }
        let settings = read_in(agent, &mut transaction).await?;
        transaction.commit().await?;
        Ok(settings)
    })
    .await
}

/// The key that an Admin saved for exactly this address.
pub async fn saved_key(agent: &Agent, address: &str) -> Result<String, Error> {
    in_time(async {
        let mut transaction = begin(&agent.pool, "BEGIN READ ONLY").await?;
        open_key(agent, &mut transaction, address).await
    })
    .await
}

async fn open_key(
    agent: &Agent,
    transaction: &mut Transaction<'_, Postgres>,
    address: &str,
) -> Result<String, Error> {
    let secrets = &agent.secrets;
    let key = secrets
        .open(transaction, Credential::ModelKey, address)
        .await?;
    key.ok_or(Error::KeyNeeded)
}

async fn read_in(
    agent: &Agent,
    transaction: &mut Transaction<'_, Postgres>,
) -> Result<ModelSettings, Error> {
    let settings: Option<(String, String)> =
        sqlx::query_as("SELECT address, model FROM agent.model_settings")
            .fetch_optional(&mut **transaction)
            .await?;
    let secrets = &agent.secrets;
    let saved = secrets.saved(transaction, Credential::ModelKey).await?;
    let Some(((address, model), saved)) = settings.zip(saved) else {
        return Ok(ModelSettings { connection: None });
    };
    let is_key_usable = secrets
        .is_usable(transaction, Credential::ModelKey, &address)
        .await?;
    let connection = Connection {
        address,
        model,
        key_saved_at: format!("{:.6}", saved.at),
        key_saved_by: saved.by,
        is_key_usable,
    };
    Ok(ModelSettings {
        connection: Some(connection),
    })
}

/// `start` is the statement that begins the transaction.
async fn begin(
    pool: &PgPool,
    start: &'static str,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin_with(start).await?;
    // As SET LOCAL, which takes no parameter.
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(format!("{}ms", LOCK_LIMIT.as_millis()))
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

async fn in_time<T>(answer: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    let answer = timeout(ANSWER_LIMIT, answer).await;
    answer.unwrap_or_else(|_| Err(Error::Database("no answer in time".to_owned())))
}
