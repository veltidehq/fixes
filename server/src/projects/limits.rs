//! The limits of a Project. They apply to Runs that start after the save.

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use super::Error;
use super::project::{Project, Row};
use crate::access::actor::{Actor, ProjectRole, has_still_role};
use crate::access::audit::limits::{begin, in_time};
use crate::access::audit::{self, Action, Subject};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ProjectLimits {
    pub runs_at_one_time: i32,
    pub run_time_seconds: i32,
}

/// Saves the limits with their entry in the audit record. The same limits again write nothing.
pub async fn save(
    pool: &PgPool,
    id: Uuid,
    limits: ProjectLimits,
    actor: &Actor,
) -> Result<Project, Error> {
    in_time(async {
        let mut transaction = begin(pool, "BEGIN").await?;
        // Without the role, a Project is one that does not exist.
        if !has_still_role(&mut transaction, actor.id, id, ProjectRole::Maintainer).await? {
            return Err(Error::NotFound);
        }
        let project: Option<Row> =
            sqlx::query_as("SELECT * FROM projects.projects WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(&mut *transaction)
                .await?;
        let project = project.ok_or(Error::NotFound)?;
        if project.limits() == Some(limits) {
            return Ok(project.into());
        }
        let changed: Row = sqlx::query_as(
            "UPDATE projects.projects SET runs_at_one_time = $2, run_time_seconds = $3
             WHERE id = $1 RETURNING *",
        )
        .bind(id)
        .bind(limits.runs_at_one_time)
        .bind(limits.run_time_seconds)
        .fetch_one(&mut *transaction)
        .await?;
        let subject = Subject::Project {
            id,
            name: &changed.name,
        };
        let action = Action::ProjectLimitsChanged;
        audit::record(&mut transaction, action, actor.id, subject).await?;
        transaction.commit().await?;
        Ok(changed.into())
    })
    .await?
}
