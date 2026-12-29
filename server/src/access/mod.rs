//! Who a person is: sign-in with the identity provider, people and sessions.

pub mod actor;
pub mod audit;
mod cookies;
mod error;
mod people;
pub mod project_roles;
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
#[cfg(test)]
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

pub use error::Error;
use people::Me;
use people::Person;
pub use people::Session;
use provider::Provider;
use roles::{PeoplePage, PeopleQuery};
pub use settings::Settings;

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

    /// For an operation that needs two modules in one transaction, which `httpapi` starts.
    pub fn pool(&self) -> &PgPool {
        &self.pool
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

async fn list_people(
    State(access): State<Access>,
    query: Result<Query<PeopleQuery>, QueryRejection>,
) -> Result<Json<PeoplePage>, Error> {
    let provider = access.provider.as_ref().ok_or(Error::NotSetUp)?;
    let Query(query) = query.map_err(|_| Error::InvalidRequest)?;
    let page = roles::list(&access.pool, query, provider.issuer()).await?;
    Ok(Json(page))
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
        by: session.me.person.id,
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

async fn me(Extension(session): Extension<Session>) -> Json<Me> {
    Json(session.me)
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
    let me = Me {
        person: person(None),
        project_roles: actor::examples(),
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
        ("Me", json!(me)),
        (
            "Me",
            json!(Me {
                person: person(Some("ada@example.com")),
                project_roles: Vec::new(),
            }),
        ),
        ("PeoplePage", json!(page(None))),
        ("PeoplePage", json!(page(Some("a-cursor")))),
        ("SignInSettings", json!(settings)),
    ];
    examples.extend(audit::answer_examples());
    examples.extend(project_roles::answer_examples());
    examples
}
