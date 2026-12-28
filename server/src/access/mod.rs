//! Who a person is: sign-in with the identity provider, people and sessions.

pub mod audit;
mod cookies;
mod people;
mod provider;
mod roles;
mod settings;
mod sign_in;

#[cfg(test)]
#[path = "../../tests/identity_provider/mod.rs"]
mod identity_provider;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub use tests::{Log, log_everything};

use std::fmt;
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use audit::limits::Failure;
use people::Person;
pub use people::Session;
use provider::Provider;
use roles::{Cursor, PeoplePage};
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
    /// The role is gone since the check before the operation.
    Forbidden,
    InvalidRequest,
    /// The file would not have all entries that match.
    TooManyEntries,
    NotFound,
    /// Afterwards no Admin could sign in.
    LastAdmin,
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
            Self::Setting { .. }
            | Self::Client
            | Self::NotSetUp
            | Self::SignedOut
            | Self::Forbidden
            | Self::InvalidRequest
            | Self::TooManyEntries
            | Self::NotFound
            | Self::LastAdmin => ("server", "unexpected"),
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
            Self::Forbidden => formatter.write_str("the role does not permit this"),
            Self::InvalidRequest => formatter.write_str("the request is not readable"),
            Self::TooManyEntries => formatter.write_str("too many entries for one file"),
            Self::NotFound => formatter.write_str("no such person"),
            Self::LastAdmin => formatter.write_str("no other Admin can sign in"),
            other => {
                let (reason, cause) = other.sign_in_failure();
                write!(formatter, "{reason}: {cause}")
            }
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
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "Your role does not permit this.",
            ),
            Self::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Fixes cannot read this request.",
            ),
            Self::TooManyEntries => (
                StatusCode::BAD_REQUEST,
                "too_many_entries",
                "More than 50,000 entries match.",
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This person does not exist.",
            ),
            Self::LastAdmin => (
                StatusCode::CONFLICT,
                "last_admin",
                "Fixes needs one Admin who can sign in.",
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
                tracing::warn!(cause = %error, "a request to the API failed");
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
        .route("/people", get(list_people))
        .route("/people/{person_id}", patch(change_role))
        .route("/people/me", get(me))
        .route("/sign-in-settings", get(sign_in_settings))
        .route("/sessions/current", delete(sign_out))
        .merge(audit::routes())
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

#[derive(Deserialize)]
struct PageQuery {
    cursor: Option<String>,
}

async fn list_people(
    State(access): State<Access>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<PeoplePage>, Error> {
    let Query(PageQuery { cursor }) = query.map_err(|_| Error::InvalidRequest)?;
    let after = match cursor {
        Some(cursor) => Some(Cursor::read(&cursor).ok_or(Error::InvalidRequest)?),
        None => None,
    };
    Ok(Json(roles::list(&access.pool, after).await?))
}

/// NOTE: an enum, because a struct with this one field also accepts the body `[true]`.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RoleChange {
    IsAdmin(bool),
}

async fn change_role(
    State(access): State<Access>,
    Extension(session): Extension<Session>,
    person: Result<Path<Uuid>, PathRejection>,
    change: Result<Json<RoleChange>, JsonRejection>,
) -> Result<Json<Person>, Error> {
    let provider = access.provider.as_ref().ok_or(Error::NotSetUp)?;
    let Json(RoleChange::IsAdmin(is_admin)) = change.map_err(|_| Error::InvalidRequest)?;
    let change = roles::Change {
        by: session.person.id,
        // What is not a UUID is nobody. The answer says so only after the second check of the role.
        person: person.ok().map(|Path(person)| person),
        is_admin,
        issuer: provider.issuer(),
    };
    Ok(Json(roles::change(&access.pool, change).await?))
}

/// What an Admin sees of the sign-in settings. The client secret stays in `Provider`.
#[derive(Serialize)]
struct SignInSettings {
    issuer: String,
    client_id: String,
    redirect_url: String,
    first_admin: String,
}

async fn sign_in_settings(State(access): State<Access>) -> Result<Json<SignInSettings>, Error> {
    let provider = access.provider.as_ref().ok_or(Error::NotSetUp)?;
    Ok(Json(provider.shown_settings()))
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

/// One value of each answer for each schema of the contract, for the test that compares the fields.
#[cfg(test)]
pub fn answer_examples() -> Vec<(&'static str, serde_json::Value)> {
    let person = |email: Option<&str>| people::Person {
        id: Uuid::now_v7(),
        name: "Ada Lovelace".to_owned(),
        email: email.map(str::to_owned),
        is_admin: true,
    };
    let page = |next_cursor: Option<&str>| PeoplePage {
        people: vec![person(None)],
        next_cursor: next_cursor.map(str::to_owned),
    };
    let settings = SignInSettings {
        issuer: "https://accounts.example".to_owned(),
        client_id: "fixes".to_owned(),
        redirect_url: "https://fixes.example/sign-in/callback".to_owned(),
        first_admin: "ada@example.com".to_owned(),
    };
    let mut examples = vec![
        ("Person", json!(person(None))),
        ("Person", json!(person(Some("ada@example.com")))),
        ("PeoplePage", json!(page(None))),
        ("PeoplePage", json!(page(Some("a-cursor")))),
        ("SignInSettings", json!(settings)),
    ];
    examples.extend(audit::answer_examples());
    examples
}
