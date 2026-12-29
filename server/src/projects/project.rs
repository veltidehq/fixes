//! One Project as PostgreSQL has it and as the API shows it.

use jiff::Timestamp;
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::Error;
use super::limits::ProjectLimits;
use crate::access::audit::limits::{begin, in_time};
use crate::github::{Known, Reason};

/// The result of the last connection test.
#[derive(Debug, Serialize)]
pub struct ProjectConnection {
    pub tested_at: String,
    /// `None` is a pass.
    pub reason: Option<Reason>,
    /// The HTTP status of GitHub.
    pub status: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    pub repository: String,
    pub repository_url: String,
    pub connection: ProjectConnection,
    /// `None` until somebody sets them.
    pub limits: Option<ProjectLimits>,
}

/// The columns of `projects.projects`.
#[derive(FromRow)]
pub struct Row {
    pub id: Uuid,
    pub name: String,
    github_address: String,
    repository_id: i64,
    repository: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    tested_at: Timestamp,
    test_reason: Option<Reason>,
    test_status: Option<i32>,
    runs_at_one_time: Option<i32>,
    run_time_seconds: Option<i32>,
}

impl Row {
    /// How Fixes finds the repository again.
    pub fn known(&self) -> Known {
        Known {
            address: self.github_address.clone(),
            id: self.repository_id,
        }
    }

    pub fn limits(&self) -> Option<ProjectLimits> {
        // The database refuses only one of them.
        let limits = self.runs_at_one_time.zip(self.run_time_seconds)?;
        Some(ProjectLimits {
            runs_at_one_time: limits.0,
            run_time_seconds: limits.1,
        })
    }
}

impl From<Row> for Project {
    fn from(row: Row) -> Self {
        Self {
            limits: row.limits(),
            repository_url: format!("{}/{}", row.github_address, row.repository),
            id: row.id,
            name: row.name,
            repository: row.repository,
            connection: ProjectConnection {
                tested_at: format!("{:.6}", row.tested_at),
                reason: row.test_reason,
                status: row.test_status,
            },
        }
    }
}

pub async fn read(pool: &PgPool, id: Uuid) -> Result<Project, Error> {
    Ok(read_row(pool, id).await?.into())
}

pub async fn read_row(pool: &PgPool, id: Uuid) -> Result<Row, Error> {
    let found = async {
        let mut transaction = begin(pool, "BEGIN READ ONLY").await?;
        sqlx::query_as("SELECT * FROM projects.projects WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *transaction)
            .await
    };
    in_time::<_, sqlx::Error>(found)
        .await??
        .ok_or(Error::NotFound)
}

/// For a change of another module about this Project. `None`: there is no such Project.
pub async fn name_of(
    transaction: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    let name = sqlx::query_scalar("SELECT name FROM projects.projects WHERE id = $1");
    name.bind(id).fetch_optional(&mut **transaction).await
}
