//! GitHub: the App of the company, its registration and its tokens. Only this module calls GitHub.

mod calls;
mod connect;
mod connection_test;
mod failure;
mod form;
mod manifest;
mod registration;
mod repository;
mod settings;
mod token;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::access::actor::Actor;
use crate::access::audit::limits::Failure;
use crate::secrets::{self, Secrets};
use connect::{AppResult, Return};
use connection_test::GithubTest;
pub use failure::{Reason, Stopped};
use registration::{Registration, Start, Started};
pub use repository::{Known, Lookup, RepositoryName};
use settings::GithubSettings;

#[derive(Debug)]
pub enum Error {
    InvalidRequest,
    /// The person lost the role while the request waited.
    Forbidden,
    /// The address is not the root of a GitHub server that Fixes may call.
    AddressNotPermitted,
    /// No registration with this ID is open for this person.
    NotFound,
    /// No registration with this `state` is open for this person.
    RegistrationUnknown,
    /// There is no App, or its private key does not open.
    NotConnected,
    /// With a fixed cause for the log, because the text of an error can have data.
    Database(String),
    Encryption,
    Random,
    /// The HTTP client for GitHub did not start, for example without any trusted certificate.
    Client,
    /// The task that finishes a registration stopped.
    Task,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest => formatter.write_str("the request is not readable"),
            Self::Forbidden => formatter.write_str("the role does not permit this"),
            Self::AddressNotPermitted => formatter.write_str("the address is not permitted"),
            Self::NotFound => formatter.write_str("no such registration"),
            Self::RegistrationUnknown => formatter.write_str("no registration for this state"),
            Self::NotConnected => formatter.write_str("no App that Fixes can use"),
            Self::Database(cause) => write!(formatter, "database: {cause}"),
            Self::Encryption => formatter.write_str("the encryption failed"),
            Self::Random => formatter.write_str("no random numbers"),
            Self::Client => formatter.write_str("the HTTP client for GitHub failed"),
            Self::Task => formatter.write_str("the task of a registration stopped"),
        }
    }
}

impl std::error::Error for Error {}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::Database(failure.0)
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Failure::from(error).into()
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
        let bad_request = StatusCode::BAD_REQUEST;
        let (status, code, message) = match self {
            Self::InvalidRequest => (
                bad_request,
                "invalid_request",
                "Fixes cannot read this request.",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "Your role does not permit this.",
            ),
            Self::AddressNotPermitted => (
                bad_request,
                "address_not_permitted",
                "This address is not permitted.",
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "Fixes does not know this registration. Start again in Settings, GitHub.",
            ),
            Self::RegistrationUnknown => (
                bad_request,
                "registration_unknown",
                "Fixes does not know this registration.",
            ),
            Self::NotConnected => (
                bad_request,
                "not_connected",
                "Fixes has no GitHub App that it can use.",
            ),
            // No catch-all here, so that a new error cannot answer as a database that is away.
            error @ (Self::Database(_)
            | Self::Encryption
            | Self::Random
            | Self::Client
            | Self::Task) => {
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
pub struct Github {
    pool: PgPool,
    secrets: Secrets,
    /// The address at which a browser opens Fixes, without a path.
    fixes: Arc<str>,
    /// Each return holds it for reading. A return that failed waits for the others with it.
    returns: Arc<RwLock<()>>,
}

impl Github {
    pub fn new(pool: PgPool, secrets: Secrets, fixes: &str) -> Self {
        Self {
            pool,
            secrets,
            fixes: fixes.into(),
            returns: Arc::default(),
        }
    }

    /// Waits for each return on its way, also without its browser, because GitHub gives a key one time.
    pub async fn finish_returns(&self) {
        drop(self.returns.write().await);
    }

    /// With an encryption key that only tests have.
    #[cfg(test)]
    pub fn of_a_test(pool: PgPool) -> Self {
        // 32 zero bytes in base64.
        let key = format!("{}=", "A".repeat(43));
        let setting = |name: &str| (name == "FIXES_ENCRYPTION_KEY").then(|| key.clone());
        let secrets = Secrets::read(setting).unwrap();
        Self::new(pool, secrets, "https://fixes.example")
    }
}

/// The operations of this module below `/api/v1`. They need the role check, which also gives the `Actor`.
pub fn api_routes() -> Router<Github> {
    Router::new()
        .route("/github-settings", get(read_settings))
        .route("/github-registrations", post(start_registration))
        .route(
            "/github-registrations/{registration_id}/form",
            get(open_form),
        )
        .route("/github-apps", post(connect_app))
        .route("/github-tests", post(test_connection))
}

/// NOTE: a map, because a struct also accepts a list of its values.
type Fields = BTreeMap<String, String>;
/// NOTE: the text of a `JsonRejection` can repeat the code, so it goes nowhere.
type Body = Result<Json<Fields>, JsonRejection>;

fn read_fields(body: Body) -> Result<Fields, Error> {
    let Json(fields) = body.map_err(|_| Error::InvalidRequest)?;
    Ok(fields)
}

async fn read_settings(State(github): State<Github>) -> Result<Json<GithubSettings>, Error> {
    Ok(Json(settings::read(&github).await?))
}

async fn start_registration(
    State(github): State<Github>,
    Extension(actor): Extension<Actor>,
    body: Body,
) -> Result<(StatusCode, Json<Started>), Error> {
    let start = Start::read(read_fields(body)?)?;
    let started = registration::start(&github.pool, &start, &actor).await?;
    Ok((StatusCode::CREATED, Json(started)))
}

async fn open_form(
    State(github): State<Github>,
    Extension(actor): Extension<Actor>,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, Error> {
    let Path(id) = id.map_err(|_| Error::NotFound)?;
    let registration = Registration::with_id(&github.pool, id, actor.id).await?;
    let registration = registration.ok_or(Error::NotFound)?;
    Ok(form::page(&registration, &github.fixes))
}

async fn connect_app(
    State(github): State<Github>,
    Extension(actor): Extension<Actor>,
    body: Body,
) -> Result<Json<AppResult>, Error> {
    let returned = Return::read(read_fields(body)?)?;
    // NOTE: a task of its own, because hyper drops this handler when the browser leaves, and GitHub gives the key one time.
    let task = tokio::spawn(async move { connect::finish(&github, &returned, &actor).await });
    Ok(Json(task.await.map_err(|_| Error::Task)??))
}

async fn test_connection(State(github): State<Github>) -> Result<Json<GithubTest>, Error> {
    let app = settings::usable_app(&github).await?;
    Ok(Json(connection_test::run(&app).await?))
}

#[cfg(test)]
pub use tests::answer_examples;
