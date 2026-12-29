//! The HTTP routes: health, readiness, sign-in, the API and the web interface.

pub mod metrics;
mod project_people;
mod roles;

use std::path::Path;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderName, ORIGIN, REFERRER_POLICY,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use sqlx::{ConnectOptions, PgPool};
use tokio::time::timeout;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::{SetResponseHeader, SetResponseHeaderLayer};

use crate::access::{self, Access};
use crate::agent::{self, Agent};
use crate::github::{self, Github};
use crate::projects::{self, Projects};
use metrics::Counts;
use roles::{RULES, check_roles};

// Together well below 3 s, the longest time that a readiness request may take.
const READY_LIMIT: Duration = Duration::from_secs(1);
const CAUSE_LIMIT: Duration = Duration::from_millis(500);
// The page waits 5 s for the whole answer.
const BODY_LIMIT: Duration = Duration::from_secs(5);
const BODY_BYTES: usize = 2 * 1024 * 1024;

/// The web interface has a stricter policy in its page, which cannot say who may put it in a frame.
const POLICY: HeaderValue = HeaderValue::from_static("frame-ancestors 'none'");
/// On each answer.
const PROTECTION: [(HeaderName, &str); 2] = [
    (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (REFERRER_POLICY, "same-origin"),
];

#[derive(Clone, Copy, Debug)]
enum Error {
    NotReady,
    InvalidRequest,
    WrongOrigin,
    Forbidden,
    NotFound,
    MethodNotAllowed,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::NotReady => (
                StatusCode::SERVICE_UNAVAILABLE,
                "not_ready",
                "The database does not answer.",
            ),
            Self::InvalidRequest => (
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Fixes cannot read this request.",
            ),
            Self::WrongOrigin => (
                StatusCode::FORBIDDEN,
                "wrong_origin",
                "This request does not come from the address of Fixes.",
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "forbidden",
                "Your role does not permit this.",
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This address does not exist.",
            ),
            Self::MethodNotAllowed => (
                StatusCode::METHOD_NOT_ALLOWED,
                "method_not_allowed",
                "This address does not permit this method.",
            ),
        };
        let body = json!({"error": {"code": code, "message": message, "details": {}}});
        (status, Json(body)).into_response()
    }
}

pub fn router(
    pool: PgPool,
    access: Access,
    operations: Router<Access>,
    web: &Path,
    counts: Counts,
) -> Router {
    let assets = ServeDir::new(web.join("_app")).append_index_html_on_directories(false);
    let page = ServeDir::new(web).fallback(ServeFile::new(web.join("index.html")));
    // The browser asks each time, so that it does not show an old page after an upgrade.
    let no_cache = HeaderValue::from_static("no-cache");
    let page = SetResponseHeader::overriding(page, CACHE_CONTROL, no_cache);
    let router = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        // A page from before an upgrade asks for old assets: it needs a 404, not HTML in place of a script.
        .nest_service("/_app", assets)
        .fallback_service(page)
        .with_state(pool)
        .merge(access::sign_in_routes().with_state(access.clone()))
        .merge(api(operations, access, require_sessions));
    PROTECTION
        .into_iter()
        .fold(router, |router, (name, value)| {
            let value = HeaderValue::from_static(value);
            router.layer(SetResponseHeaderLayer::overriding(name, value))
        })
        // NOTE: only the page that posts to GitHub brings a policy of its own, which is stricter than this one.
        .layer(SetResponseHeaderLayer::if_not_present(
            CONTENT_SECURITY_POLICY,
            POLICY,
        ))
        .layer(middleware::from_fn_with_state(
            counts,
            metrics::count_answer,
        ))
}

/// The operations of all modules. The tests without a database use them too, so that no test misses one.
pub fn operations(agent: Agent, github: Github, projects: Projects) -> Router<Access> {
    access::api_routes()
        .merge(agent::api_routes().with_state(agent))
        .merge(github::api_routes().with_state(github))
        .merge(projects::api_routes().with_state(projects))
        .merge(project_people::routes())
}

/// Puts the session of a request before the operations.
type Sessions = fn(Router<Access>, &Access) -> Router<Access>;

fn require_sessions(v1: Router<Access>, access: &Access) -> Router<Access> {
    v1.route_layer(middleware::from_fn_with_state(
        access.clone(),
        access::require_session,
    ))
}

/// Closes each operation in `v1` to a request without a session or below its role, and all of `/api` to other sites.
/// `sessions` is `require_sessions`; only a test without a database gives another one.
fn api(v1: Router<Access>, access: Access, sessions: Sessions) -> Router {
    // The last layer runs first, so the role check gets the session, and only then Fixes reads the body.
    let v1 = v1.route_layer(middleware::from_fn(read_whole_body));
    let v1 = sessions(check_roles(v1, &RULES), &access);
    // NOTE: the 405 comes after both checks here, so that it goes around them.
    let v1 = v1.method_not_allowed_fallback(async || Error::MethodNotAllowed);
    let origin = middleware::from_fn_with_state(access.clone(), require_own_origin);
    let no_store = HeaderValue::from_static("no-store");
    let api = Router::new()
        .nest("/v1", v1)
        .fallback(async || Error::NotFound)
        .layer(origin)
        .layer(SetResponseHeaderLayer::overriding(CACHE_CONTROL, no_store))
        .with_state(access);
    Router::new()
        // `nest` leaves this one path to the web interface.
        .route_service("/api/", api.clone().into_service())
        .nest("/api", api)
}

/// Without this limit, a request can wait for its body after the role check as long as the client wants.
async fn read_whole_body(request: Request, next: Next) -> Result<Response, Error> {
    let (parts, body) = request.into_parts();
    let body = timeout(BODY_LIMIT, to_bytes(body, BODY_BYTES)).await;
    let Ok(Ok(body)) = body else {
        return Err(Error::InvalidRequest);
    };
    Ok(next.run(Request::from_parts(parts, Body::from(body))).await)
}

/// A browser always says from which site a change comes, so a missing `Origin` is refused too.
async fn require_own_origin(
    State(access): State<Access>,
    request: Request,
    next: Next,
) -> Result<Response, Error> {
    let is_read = [Method::GET, Method::HEAD].contains(request.method());
    let mut origins = request.headers().get_all(ORIGIN).iter();
    let is_own = origins
        .next()
        .is_some_and(|origin| origin == access.origin());
    if is_read || (is_own && origins.next().is_none()) {
        return Ok(next.run(request).await);
    }
    Err(Error::WrongOrigin)
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn readyz(State(pool): State<PgPool>) -> Result<Json<Value>, Error> {
    let answer = timeout(READY_LIMIT, sqlx::query("SELECT 1").execute(&pool)).await;
    if let Ok(Ok(_)) = answer {
        return Ok(Json(json!({"status": "ready"})));
    }
    let cause = cause(&pool).await;
    tracing::warn!(cause, "the database does not answer");
    Err(Error::NotReady)
}

/// Asks with a direct connection, because the pool reports each failed connection as a timeout.
async fn cause(pool: &PgPool) -> String {
    match timeout(CAUSE_LIMIT, pool.connect_options().connect()).await {
        Ok(Ok(_)) => "the connection pool gave no answer, but a new connection works".to_owned(),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "no answer to a new connection".to_owned(),
    }
}

#[cfg(test)]
mod tests;
