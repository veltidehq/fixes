//! The add of a Project, which needs a repository that the App reaches now.

use serde::Serialize;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::input::NewProject;
use super::project::{Project, Row};
use super::{Error, Projects};
use crate::access::actor::{Actor, is_still_admin};
use crate::access::audit::limits::{begin, in_time};
use crate::access::audit::{self, Action, Subject};
use crate::github::{Known, Lookup, Reason, RepositoryName, Stopped};

#[derive(Debug, Serialize)]
pub struct ProjectResult {
    /// The new Project. `None` with a reason, and then nothing is saved.
    pub project: Option<Project>,
    /// `None` is a pass.
    pub reason: Option<Reason>,
    pub status: Option<u16>,
}

impl From<Project> for ProjectResult {
    fn from(project: Project) -> Self {
        Self {
            project: Some(project),
            reason: None,
            status: None,
        }
    }
}

impl From<Stopped> for ProjectResult {
    fn from(stopped: Stopped) -> Self {
        Self {
            project: None,
            reason: Some(stopped.reason),
            status: stopped.status,
        }
    }
}

pub async fn add(
    projects: &Projects,
    new: &NewProject,
    actor: &Actor,
) -> Result<ProjectResult, Error> {
    let lookup = Lookup::Name(&new.repository);
    let found = projects.github.find_repository(lookup).await?;
    in_time(async {
        let mut transaction = begin(&projects.pool, "BEGIN").await?;
        // Also before a reason of GitHub, because it says something about a repository.
        if !is_still_admin(&mut transaction, actor.id).await? {
            return Err(Error::Forbidden);
        }
        let (known, repository) = match found {
            Ok(found) => found,
            Err(stopped) => return Ok(stopped.into()),
        };
        let project = save(&mut transaction, &new.name, &known, &repository).await?;
        let subject = Subject::Project {
            id: project.id,
            name: &project.name,
        };
        audit::record(&mut transaction, Action::ProjectAdded, actor.id, subject).await?;
        transaction.commit().await?;
        Ok(project.into())
    })
    .await?
}

async fn save(
    transaction: &mut Transaction<'_, Postgres>,
    name: &str,
    known: &Known,
    repository: &RepositoryName,
) -> Result<Project, Error> {
    // Of two adds together, the second one waits here for the first one.
    let saved: Option<Row> = sqlx::query_as(
        "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (github_address, repository_id) DO NOTHING RETURNING *",
    )
    .bind(Uuid::now_v7())
    .bind(name)
    .bind(&known.address)
    .bind(known.id)
    .bind(repository.as_str())
    .fetch_optional(&mut **transaction)
    .await?;
    saved.map(Project::from).ok_or(Error::RepositoryTaken)
}
