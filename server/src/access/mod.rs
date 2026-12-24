//! Who a person is: sign-in with the identity provider, people and sessions.

mod cookies;
mod people;
mod provider;
mod settings;
mod sign_in;

#[cfg(test)]
#[path = "../../tests/identity_provider/mod.rs"]
mod identity_provider;
#[cfg(test)]
mod tests;

use std::fmt;
use std::sync::Arc;

use axum::extract::{Extension, Request, State};
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde_json::json;
use sqlx::PgPool;

use people::{Person, Session};
use provider::Provider;
pub use settings::Settings;

#[derive(Debug)]
pub enum Error {
    /// A setting that is missing or not usable. It never has the value.
    Setting {
        name: &'static str,
        problem: &'static str,
    },
    /// The HTTP client for the provider did not start, for example without any trusted certificate.
    Client,
    NotSetUp,
    SignedOut,
    Database(String),
    Random,
    /// The other failures of a sign-in, with a fixed word for the log.
    Expired(&'static str),
    Cancelled,
    Provider(&'static str),
    Refused(&'static str),
}

impl Error {
    /// The reason that the failure page explains, and the cause for the log.
    fn sign_in_failure(&self) -> (&'static str, &str) {
        match self {
            Self::Expired(cause) => ("expired", cause),
            Self::Cancelled => ("cancelled", "access_denied"),
            Self::Provider(cause) => ("provider", cause),
            Self::Refused(cause) => ("refused", cause),
            Self::Database(cause) => ("server", cause),
            Self::Random => ("server", "no_random_numbers"),
            Self::Setting { .. } | Self::Client | Self::NotSetUp | Self::SignedOut => {
                ("server", "unexpected")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting { name, problem } => write!(formatter, "{name} {problem}"),
            Self::Client => formatter.write_str("the HTTP client for the identity provider failed"),
            Self::NotSetUp => formatter.write_str("sign-in is not set up"),
            Self::SignedOut => formatter.write_str("no valid session"),
            other => {
                let (reason, cause) = other.sign_in_failure();
                write!(formatter, "{reason}: {cause}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        let (status, code, message) = match self {
            Self::NotSetUp => (
                unavailable,
                "sign_in_not_set_up",
                "Sign-in is not set up in this installation.",
            ),
            Self::SignedOut => (
                StatusCode::UNAUTHORIZED,
                "signed_out",
                "Sign in to use Fixes.",
            ),
            // No catch-all here, so that a new error cannot answer as a database that is away.
            error @ (Self::Database(_)
            | Self::Random
            | Self::Setting { .. }
            | Self::Client
            | Self::Expired(_)
            | Self::Cancelled
            | Self::Provider(_)
            | Self::Refused(_)) => {
                tracing::warn!(cause = %error, "a session cannot be checked");
                (unavailable, "not_ready", "The database does not answer.")
            }
        };
        let body = json!({"error": {"code": code, "message": message, "details": {}}});
        (status, Json(body)).into_response()
    }
}

/// What the routes of this module need. `main.rs` makes the only one.
#[derive(Clone)]
pub struct Access {
    pool: PgPool,
    origin: Arc<str>,
    /// Without it, sign-in is not set up and each operation is closed.
    provider: Option<Arc<Provider>>,
}

impl Access {
    pub fn new(pool: PgPool, settings: Settings) -> Result<Self, Error> {
        let Settings { url, sign_in } = settings;
        let provider = sign_in.map(|sign_in| Provider::new(sign_in, &url));
        Ok(Self {
            pool,
            origin: url.origin().ascii_serialization().into(),
            provider: provider.transpose()?.map(Arc::new),
        })
    }

    /// The `Origin` that a browser sends for a request from a page of Fixes.
    pub fn origin(&self) -> &str {
        &self.origin
    }
}

/// The addresses outside the API that a browser opens to sign in.
pub fn sign_in_routes() -> Router<Access> {
    sign_in::routes()
}

/// The operations of this module below `/api/v1`. They need `require_session`.
pub fn api_routes() -> Router<Access> {
    Router::new()
        .route("/people/me", get(me))
        .route("/sessions/current", delete(sign_out))
}

/// Lets only a request with a valid session pass, and reads the person and the role again each time.
pub async fn require_session(
    State(access): State<Access>,
    mut request: Request,
    next: Next,
) -> Result<Response, Error> {
    if access.provider.is_none() {
        return Err(Error::NotSetUp);
    }
    let secret = cookies::session_value(request.headers()).ok_or(Error::SignedOut)?;
    let session = people::find_session(&access.pool, secret).await?;
    let session = session.ok_or(Error::SignedOut)?;
    request.extensions_mut().insert(session);
    Ok(next.run(request).await)
}

async fn me(Extension(session): Extension<Session>) -> Json<Person> {
    Json(session.person)
}

async fn sign_out(
    State(access): State<Access>,
    Extension(session): Extension<Session>,
) -> Result<Response, Error> {
    people::end_session(&access.pool, &session).await?;
    let cookie = [(SET_COOKIE, cookies::clear_session())];
    Ok((StatusCode::NO_CONTENT, cookie).into_response())
}
