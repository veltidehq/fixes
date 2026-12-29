//! The Projects: each with its own ID, its repository at GitHub and its limits.

mod add;
mod connection_test;
mod input;
mod limits;
mod list;
mod project;

#[cfg(test)]
mod tests;

use std::fmt;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Extension, Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::access::actor::Actor;
use crate::access::audit::limits::Failure;
use crate::github::{self, Github};
use add::ProjectResult;
use input::{LimitFields, NewProject, TextFields};
use limits::ProjectLimits;
use list::{Cursor, ProjectPage};
use project::Project;
pub use project::name_of;

#[derive(Debug)]
pub enum Error {
    InvalidRequest,
    /// The person lost the role while the request waited.
    Forbidden,
    /// There is no such Project, or the person has no access to it.
    NotFound,
    /// The repository has a Project already.
    RepositoryTaken,
    /// With a fixed cause for the log, because the text of an error can have data.
    Database(String),
    /// Fixes did not come to a question to GitHub. A failure of GitHub itself is a result.
    Github(github::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest => formatter.write_str("the request is not readable"),
            Self::Forbidden => formatter.write_str("the role does not permit this"),
            Self::NotFound => formatter.write_str("no such Project"),
            Self::RepositoryTaken => formatter.write_str("the repository has a Project"),
            Self::Database(cause) => write!(formatter, "database: {cause}"),
            Self::Github(error) => error.fmt(formatter),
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

impl From<github::Error> for Error {
    fn from(error: github::Error) -> Self {
        Self::Github(error)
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
            // NOTE: the words of `httpapi`, so that nobody without access learns that a Project exists.
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This address does not exist.",
            ),
            Self::RepositoryTaken => (
                StatusCode::CONFLICT,
                "repository_taken",
                "This repository has a Project already.",
            ),
            Self::Github(error) => return error.into_response(),
            error @ Self::Database(_) => {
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
pub struct Projects {
    pool: PgPool,
    github: Github,
}

impl Projects {
    pub fn new(pool: PgPool, github: Github) -> Self {
        Self { pool, github }
    }
}

/// The operations of this module below `/api/v1`. They need the role check, which also gives the `Actor`.
pub fn api_routes() -> Router<Projects> {
    Router::new()
        .route("/projects", get(list_projects).post(add_project))
        .route("/projects/{project_id}", get(read_project))
        .route("/projects/{project_id}/limits", put(save_limits))
        .route("/projects/{project_id}/tests", post(test_connection))
}

/// An ID that is no UUID is the ID of no Project.
type Id = Result<Path<Uuid>, PathRejection>;

fn read_id(id: Id) -> Result<Uuid, Error> {
    let Path(id) = id.map_err(|_| Error::NotFound)?;
    Ok(id)
}

async fn list_projects(
    State(projects): State<Projects>,
    Extension(actor): Extension<Actor>,
    RawQuery(query): RawQuery,
) -> Result<Json<ProjectPage>, Error> {
    let after = Cursor::of_query(query.as_deref())?;
    Ok(Json(
        list::list(&projects.pool, &actor.visible_projects(), after).await?,
    ))
}

async fn add_project(
    State(projects): State<Projects>,
    Extension(actor): Extension<Actor>,
    body: Result<Json<TextFields>, JsonRejection>,
) -> Result<Json<ProjectResult>, Error> {
    let Json(fields) = body.map_err(|_| Error::InvalidRequest)?;
    let new = NewProject::read(fields).ok_or(Error::InvalidRequest)?;
    Ok(Json(add::add(&projects, &new, &actor).await?))
}

async fn read_project(State(projects): State<Projects>, id: Id) -> Result<Json<Project>, Error> {
    Ok(Json(project::read(&projects.pool, read_id(id)?).await?))
}

async fn save_limits(
    State(projects): State<Projects>,
    Extension(actor): Extension<Actor>,
    id: Id,
    body: Result<Json<LimitFields>, JsonRejection>,
) -> Result<Json<Project>, Error> {
    let id = read_id(id)?;
    let Json(fields) = body.map_err(|_| Error::InvalidRequest)?;
    let limits = ProjectLimits::read(fields).ok_or(Error::InvalidRequest)?;
    Ok(Json(
        limits::save(&projects.pool, id, limits, &actor).await?,
    ))
}

async fn test_connection(
    State(projects): State<Projects>,
    Extension(actor): Extension<Actor>,
    id: Id,
) -> Result<Json<Project>, Error> {
    let id = read_id(id)?;
    Ok(Json(connection_test::run(&projects, id, &actor).await?))
}

#[cfg(test)]
pub use tests::answer_examples;
