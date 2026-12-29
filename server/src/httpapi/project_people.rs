//! The people of a Project. `access` owns the roles and `projects` the name for the entry, so this module connects them.

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use uuid::Uuid;

use crate::access::actor::Actor;
use crate::access::audit::limits::{begin, in_time};
use crate::access::project_roles::{self, Change, NewState, PageQuery, ProjectPeoplePage};
use crate::access::{Access, Error};
use crate::projects;

pub fn routes() -> Router<Access> {
    Router::new()
        .route("/projects/{project_id}/people", get(list))
        .route("/projects/{project_id}/people/{person_id}", patch(change))
}

async fn list(
    State(access): State<Access>,
    project: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Json<ProjectPeoplePage>, Error> {
    let Path(project) = project.map_err(|_| Error::ProjectNotFound)?;
    let Query(query) = query.map_err(|_| Error::InvalidRequest)?;
    let page = in_time(async {
        // Each question sees the same rows, so the counts agree with the people.
        let start = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";
        let mut transaction = begin(access.pool(), start).await?;
        // An Admin comes here also with the ID of no Project.
        let name = projects::name_of(&mut transaction, project).await?;
        name.ok_or(Error::ProjectNotFound)?;
        project_roles::list(&mut transaction, project, query).await
    });
    Ok(Json(page.await??))
}

async fn change(
    State(access): State<Access>,
    Extension(actor): Extension<Actor>,
    ids: Result<Path<(String, String)>, PathRejection>,
    body: Result<Json<NewState>, JsonRejection>,
) -> Result<StatusCode, Error> {
    let Path((project, person)) = ids.map_err(|_| Error::ProjectNotFound)?;
    let project = Uuid::parse_str(&project).map_err(|_| Error::ProjectNotFound)?;
    let Json(to) = body.map_err(|_| Error::InvalidRequest)?;
    let saved = in_time(async {
        let mut transaction = begin(access.pool(), "BEGIN").await?;
        let name = projects::name_of(&mut transaction, project).await?;
        let change = Change {
            by: actor.id,
            project,
            project_name: &name.ok_or(Error::ProjectNotFound)?,
            // What is not a UUID is nobody. The answer says so only after the second check of the role.
            person: Uuid::parse_str(&person).ok(),
            to,
        };
        project_roles::change(&mut transaction, change).await?;
        transaction.commit().await?;
        Ok::<_, Error>(())
    });
    saved.await??;
    Ok(StatusCode::NO_CONTENT)
}
