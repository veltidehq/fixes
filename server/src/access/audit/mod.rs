//! The audit record: who changed what, and when. Each module writes its entries with `record`.

mod entries;
mod entry;
mod file;
mod filter;
pub mod limits;

use axum::extract::{RawQuery, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{Access, Error};
use entries::AuditPage;
use filter::{Cursor, Filter};

/// What a person did. `AuditAction` in `api/openapi.yaml` has the same names, and a test compares them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    FirstAdminNamed,
    RoleGiven,
    RoleTaken,
    /// The address or the model name.
    ModelChanged,
    ModelKeySaved,
    GithubAppConnected,
    GithubPrivateKeySaved,
    GithubWebhookSecretSaved,
    ProjectAdded,
    ProjectLimitsChanged,
    MaintainerRoleGiven,
    ViewerRoleGiven,
    ProjectRoleTaken,
    ApproverNamed,
    ApproverRemoved,
}

impl Action {
    pub const ALL: [Self; 15] = [
        Self::FirstAdminNamed,
        Self::RoleGiven,
        Self::RoleTaken,
        Self::ModelChanged,
        Self::ModelKeySaved,
        Self::GithubAppConnected,
        Self::GithubPrivateKeySaved,
        Self::GithubWebhookSecretSaved,
        Self::ProjectAdded,
        Self::ProjectLimitsChanged,
        Self::MaintainerRoleGiven,
        Self::ViewerRoleGiven,
        Self::ProjectRoleTaken,
        Self::ApproverNamed,
        Self::ApproverRemoved,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::FirstAdminNamed => "first_admin_named",
            Self::RoleGiven => "role_given",
            Self::RoleTaken => "role_taken",
            Self::ModelChanged => "model_changed",
            Self::ModelKeySaved => "model_key_saved",
            Self::GithubAppConnected => "github_app_connected",
            Self::GithubPrivateKeySaved => "github_private_key_saved",
            Self::GithubWebhookSecretSaved => "github_webhook_secret_saved",
            Self::ProjectAdded => "project_added",
            Self::ProjectLimitsChanged => "project_limits_changed",
            Self::MaintainerRoleGiven => "maintainer_role_given",
            Self::ViewerRoleGiven => "viewer_role_given",
            Self::ProjectRoleTaken => "project_role_taken",
            Self::ApproverNamed => "approver_named",
            Self::ApproverRemoved => "approver_removed",
        }
    }
}

/// What a change is about. The entry keeps the name of this moment.
#[derive(Clone, Copy)]
pub enum Subject<'a> {
    /// The install itself, for example its model.
    Install,
    Person(Uuid),
    /// The rights of a person in a Project, to which the entry then belongs.
    PersonInProject {
        person: Uuid,
        project: Uuid,
        project_name: &'a str,
    },
    /// The entry then also belongs to this Project.
    Project {
        id: Uuid,
        name: &'a str,
    },
}

/// Writes the entry of a change in the transaction of that change: `person` did it, and it changed `subject`.
/// After an error, the caller must not commit.
pub async fn record(
    transaction: &mut Transaction<'_, Postgres>,
    action: Action,
    person: Uuid,
    subject: Subject<'_>,
) -> Result<(), sqlx::Error> {
    // The filter refuses an action that is not in the list, and nobody can remove its entry.
    debug_assert!(Action::ALL.contains(&action), "{action:?} is not in `ALL`");
    let (kind, changed_person, project) = match subject {
        Subject::Install => (None, None, None),
        Subject::Person(id) => (Some("person"), Some(id), None),
        Subject::PersonInProject {
            person,
            project,
            project_name,
        } => (Some("person"), Some(person), Some((project, project_name))),
        Subject::Project { id, name } => (Some("project"), None, Some((id, name))),
    };
    let written = sqlx::query(
        "INSERT INTO access.audit_entries (id, action, person_id, person_name, person_email,
             subject_kind, subject_id, subject_name, subject_email, project_id, project_name)
         SELECT $1, $2, person.id, person.name, person.email,
             $4, coalesce(subject.id, $6), coalesce(subject.name, $7), subject.email, $6, $7
         FROM access.people AS person LEFT JOIN access.people AS subject ON subject.id = $5
         WHERE person.id = $3 AND ($5 IS NULL OR subject.id IS NOT NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(action.name())
    .bind(person)
    .bind(kind)
    .bind(changed_person)
    .bind(project.map(|(id, _)| id))
    .bind(project.map(|(_, name)| name))
    .execute(&mut **transaction)
    .await?;
    // PostgreSQL reports no error when a person is missing, or when a trigger drops the row.
    if written.rows_affected() == 1 {
        Ok(())
    } else {
        Err(sqlx::Error::RowNotFound)
    }
}

pub fn routes() -> Router<Access> {
    Router::new()
        .route("/audit-entries", get(list_entries))
        .route("/audit-entries/export", get(export_entries))
}

async fn list_entries(
    State(access): State<Access>,
    RawQuery(query): RawQuery,
) -> Result<Json<AuditPage>, Error> {
    let mut parameters = filter::parameters(query.as_deref()).ok_or(Error::InvalidRequest)?;
    let after = match parameters.remove("cursor") {
        Some(cursor) => Some(Cursor::read(&cursor).ok_or(Error::InvalidRequest)?),
        None => None,
    };
    let filter = Filter::read(parameters).ok_or(Error::InvalidRequest)?;
    Ok(Json(entries::list(&access.pool, &filter, after).await?))
}

async fn export_entries(
    State(access): State<Access>,
    RawQuery(query): RawQuery,
) -> Result<Response, Error> {
    let parameters = filter::parameters(query.as_deref()).ok_or(Error::InvalidRequest)?;
    let filter = Filter::read(parameters).ok_or(Error::InvalidRequest)?;
    let entries = entries::all(&access.pool, &filter).await?;
    let headers = [
        (CONTENT_TYPE, "text/csv; charset=utf-8"),
        (
            CONTENT_DISPOSITION,
            "attachment; filename=\"fixes-audit-record.csv\"",
        ),
    ];
    Ok((headers, file::of(&entries)).into_response())
}

#[cfg(test)]
pub use entries::answer_examples;

#[cfg(test)]
mod tests;
