//! The audit record: who changed what, and when. Each module writes its entries with `record`.

mod entries;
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
}

impl Action {
    pub const ALL: [Self; 8] = [
        Self::FirstAdminNamed,
        Self::RoleGiven,
        Self::RoleTaken,
        Self::ModelChanged,
        Self::ModelKeySaved,
        Self::GithubAppConnected,
        Self::GithubPrivateKeySaved,
        Self::GithubWebhookSecretSaved,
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
        }
    }
}

/// The person who asks, for the modules that do not know sessions. The role check puts it into each request.
#[derive(Clone)]
pub struct Actor {
    pub id: Uuid,
    /// The name at the start of this request.
    pub name: String,
}

/// Says whether the person is an Admin now, and keeps the role until the end of the transaction.
/// Each change that waits after the role check needs it: the role can go away during the wait.
pub async fn is_still_admin(
    transaction: &mut Transaction<'_, Postgres>,
    person: Uuid,
) -> Result<bool, sqlx::Error> {
    let is_admin = sqlx::query_scalar("SELECT is_admin FROM access.people WHERE id = $1 FOR SHARE");
    let is_admin: Option<bool> = is_admin
        .bind(person)
        .fetch_optional(&mut **transaction)
        .await?;
    Ok(is_admin == Some(true))
}

/// Writes the entry of a change in the transaction of that change: `person` did it, and it changed `subject`.
/// A change that is not about a person has no `subject`. After an error, the caller must not commit.
pub async fn record(
    transaction: &mut Transaction<'_, Postgres>,
    action: Action,
    person: Uuid,
    subject: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    // The filter refuses an action that is not in the list, and nobody can remove its entry.
    debug_assert!(Action::ALL.contains(&action), "{action:?} is not in `ALL`");
    let written = sqlx::query(
        "INSERT INTO access.audit_entries (id, action, person_id, person_name, person_email,
             subject_id, subject_name, subject_email)
         SELECT $1, $2, person.id, person.name, person.email, subject.id, subject.name, subject.email
         FROM access.people AS person LEFT JOIN access.people AS subject ON subject.id = $4
         WHERE person.id = $3 AND ($4 IS NULL OR subject.id IS NOT NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(action.name())
    .bind(person)
    .bind(subject)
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
