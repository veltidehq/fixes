//! The model: its endpoint, its key and the test of the connection. Only this module calls it.

mod change;
mod client;
mod connection_test;
mod settings;

#[cfg(test)]
mod tests;

use std::fmt;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;
use sqlx::PgPool;

use crate::access::audit::Actor;
use crate::secrets::{self, Secrets};
use change::{Fields, ModelChange};
use connection_test::ModelTest;
use settings::ModelSettings;

#[derive(Debug)]
pub enum Error {
    InvalidRequest,
    /// The person lost the role while the request waited.
    Forbidden,
    /// The address is not `https`, or it has more than a path.
    AddressNotPermitted,
    /// The request has no key, and no saved one opens for its address.
    KeyNeeded,
    /// With a fixed cause for the log, because the text of an error can have data.
    Database(String),
    Encryption,
    /// The HTTP client for the model did not start, for example without any trusted certificate.
    Client,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest => formatter.write_str("the request is not readable"),
            Self::Forbidden => formatter.write_str("the role does not permit this"),
            Self::AddressNotPermitted => formatter.write_str("the address is not permitted"),
            Self::KeyNeeded => formatter.write_str("no key for this address"),
            Self::Database(cause) => write!(formatter, "database: {cause}"),
            Self::Encryption => formatter.write_str("the encryption failed"),
            Self::Client => formatter.write_str("the HTTP client for the model failed"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(match error {
            sqlx::Error::Database(error) => {
                format!("SQLSTATE {}", error.code().unwrap_or_default())
            }
            sqlx::Error::RowNotFound => "a row that must exist is missing".to_owned(),
            _ => "the connection failed".to_owned(),
        })
    }
}

impl From<secrets::Error> for Error {
    fn from(error: secrets::Error) -> Self {
        match error {
            secrets::Error::Database(error) => error.into(),
            secrets::Error::Encryption | secrets::Error::Setting { .. } => Self::Encryption,
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Fixes cannot read this request.",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "Your role does not permit this.",
            ),
            Self::AddressNotPermitted => (
                StatusCode::BAD_REQUEST,
                "address_not_permitted",
                "This address is not permitted.",
            ),
            Self::KeyNeeded => (
                StatusCode::BAD_REQUEST,
                "key_needed",
                "This address needs its key.",
            ),
            // No catch-all here, so that a new error cannot answer as a database that is away.
            error @ (Self::Database(_) | Self::Encryption | Self::Client) => {
                tracing::warn!(cause = %error, "a request to the API failed");
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "not_ready",
                    "The database does not answer.",
                )
            }
        };
        let body = json!({"error": {"code": code, "message": message, "details": {}}});
        (status, Json(body)).into_response()
    }
}

/// What the routes of this module need. `main.rs` makes the only one.
#[derive(Clone)]
pub struct Agent {
    pool: PgPool,
    secrets: Secrets,
}

impl Agent {
    pub fn new(pool: PgPool, secrets: Secrets) -> Self {
        Self { pool, secrets }
    }

    /// With an encryption key that only tests have.
    #[cfg(test)]
    pub fn of_a_test(pool: PgPool) -> Self {
        // 32 zero bytes in base64.
        let key = format!("{}=", "A".repeat(43));
        let setting = |name: &str| (name == "FIXES_ENCRYPTION_KEY").then(|| key.clone());
        Self::new(pool, Secrets::read(setting).unwrap())
    }
}

/// The operations of this module below `/api/v1`. They need the role check, which also gives the `Actor`.
pub fn api_routes() -> Router<Agent> {
    Router::new()
        .route("/model-settings", get(read_settings).put(save_settings))
        .route("/model-tests", post(test_connection))
}

/// NOTE: the text of a `JsonRejection` can repeat the key, so it goes nowhere.
fn read_change(body: Result<Json<Fields>, JsonRejection>) -> Result<ModelChange, Error> {
    let Json(fields) = body.map_err(|_| Error::InvalidRequest)?;
    ModelChange::read(fields)
}

async fn read_settings(State(agent): State<Agent>) -> Result<Json<ModelSettings>, Error> {
    Ok(Json(settings::read(&agent).await?))
}

async fn save_settings(
    State(agent): State<Agent>,
    Extension(actor): Extension<Actor>,
    body: Result<Json<Fields>, JsonRejection>,
) -> Result<Json<ModelSettings>, Error> {
    let change = read_change(body)?;
    Ok(Json(settings::save(&agent, &change, &actor).await?))
}

async fn test_connection(
    State(agent): State<Agent>,
    body: Result<Json<Fields>, JsonRejection>,
) -> Result<Json<ModelTest>, Error> {
    let change = read_change(body)?;
    let key = match change.key {
        Some(key) => key,
        None => settings::saved_key(&agent, &change.address).await?,
    };
    let test = connection_test::run(&change.endpoint, &change.model, &key).await?;
    Ok(Json(test))
}

#[cfg(test)]
pub use tests::answer_examples;
