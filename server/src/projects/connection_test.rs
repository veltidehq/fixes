//! The connection test of a Project, which also finds the new name of its repository.

use uuid::Uuid;

use super::project::{Project, Row, read_row};
use super::{Error, Projects};
use crate::access::actor::{Actor, ProjectRole, has_still_role};
use crate::access::audit::limits::{begin, in_time};
use crate::github::Lookup;

/// Saves the result, and gives the Project as it is after that.
pub async fn run(projects: &Projects, id: Uuid, actor: &Actor) -> Result<Project, Error> {
    let known = read_row(&projects.pool, id).await?.known();
    let found = projects
        .github
        .find_repository(Lookup::Known(&known))
        .await?;
    let (repository, stopped) = match found {
        Ok((_, repository)) => (Some(repository), None),
        Err(stopped) => (None, Some(stopped)),
    };
    in_time(async {
        let mut transaction = begin(&projects.pool, "BEGIN").await?;
        // Without the role, a Project is one that does not exist.
        if !has_still_role(&mut transaction, actor.id, id, ProjectRole::Maintainer).await? {
            return Err(Error::NotFound);
        }
        // No entry in the audit record, because GitHub gave the repository its new name.
        let tested: Option<Row> = sqlx::query_as(
            "UPDATE projects.projects
             SET repository = coalesce($2, repository), tested_at = clock_timestamp(),
                 test_reason = $3, test_status = $4
             WHERE id = $1 RETURNING *",
        )
        .bind(id)
        .bind(repository.as_ref().map(|name| name.as_str()))
        .bind(stopped.as_ref().map(|stopped| stopped.reason))
        .bind(stopped.and_then(|stopped| stopped.status).map(i32::from))
        .fetch_optional(&mut *transaction)
        .await?;
        let tested = tested.ok_or(Error::NotFound)?;
        transaction.commit().await?;
        Ok(tested.into())
    })
    .await?
}
