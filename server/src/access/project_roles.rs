//! The roles of the people in a Project, and who can approve there.

mod list;

use serde::Deserialize;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::Error;
use super::actor::{ProjectRole, is_still_admin};
use super::audit::{self, Action, Subject};
#[cfg(test)]
pub use list::answer_examples;
pub use list::{PageQuery, ProjectPeoplePage, list};

/// Without a named person, the Maintainers are the Approvers. With one, exactly the named people are.
fn can_approve(role: ProjectRole, is_named: bool, are_approvers_named: bool) -> bool {
    if are_approvers_named {
        is_named
    } else {
        role == ProjectRole::Maintainer
    }
}

/// NOTE: an enum, because a request has exactly one of the two fields.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewState {
    /// `None` takes the role.
    Role(Option<ProjectRole>),
    IsApprover(bool),
}

pub struct Change<'a> {
    /// The person who asks.
    pub by: Uuid,
    pub project: Uuid,
    pub project_name: &'a str,
    /// `None` when the request names nobody who can exist.
    pub person: Option<Uuid>,
    pub to: NewState,
}

/// Changes one person with the entries. A change that changes nothing writes nothing. After an error, the caller must
/// not commit.
pub async fn change(
    transaction: &mut Transaction<'_, Postgres>,
    change: Change<'_>,
) -> Result<(), Error> {
    // Of two changes at the same time, the second one sees each role and each name of the first one.
    sqlx::query("LOCK TABLE access.project_roles IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut **transaction)
        .await?;
    // This request perhaps waited for the lock while another one took the role.
    if !is_still_admin(transaction, change.by).await? {
        return Err(Error::ProjectNotFound);
    }
    let person: Option<Uuid> = sqlx::query_scalar("SELECT id FROM access.people WHERE id = $1")
        .bind(change.person)
        .fetch_optional(&mut **transaction)
        .await?;
    let person = person.ok_or(Error::NotFound)?;
    let before = sqlx::query_as(
        "SELECT role, is_named_approver FROM access.project_roles
         WHERE project_id = $1 AND person_id = $2",
    );
    let before: Option<(ProjectRole, bool)> = before
        .bind(change.project)
        .bind(person)
        .fetch_optional(&mut **transaction)
        .await?;
    match change.to {
        NewState::Role(role) => set_role(transaction, &change, person, before, role).await,
        NewState::IsApprover(true) => name_approver(transaction, &change, person, before).await,
        NewState::IsApprover(false) => remove_name(transaction, &change, person, before).await,
    }
}

async fn set_role(
    transaction: &mut Transaction<'_, Postgres>,
    change: &Change<'_>,
    person: Uuid,
    before: Option<(ProjectRole, bool)>,
    role: Option<ProjectRole>,
) -> Result<(), Error> {
    if before.map(|(role, _)| role) == role {
        return Ok(());
    }
    let was_named = before.is_some_and(|(_, is_named)| is_named);
    // The end of the role Maintainer always takes the right to approve.
    let is_named = was_named && role == Some(ProjectRole::Maintainer);
    if let Some(role) = role {
        sqlx::query(
            "INSERT INTO access.project_roles (project_id, person_id, role, is_named_approver)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (project_id, person_id) DO UPDATE
             SET role = excluded.role, is_named_approver = excluded.is_named_approver",
        )
        .bind(change.project)
        .bind(person)
        .bind(role)
        .bind(is_named)
        .execute(&mut **transaction)
        .await?;
    } else {
        sqlx::query("DELETE FROM access.project_roles WHERE project_id = $1 AND person_id = $2")
            .bind(change.project)
            .bind(person)
            .execute(&mut **transaction)
            .await?;
    }
    let action = match role {
        Some(ProjectRole::Maintainer) => Action::MaintainerRoleGiven,
        Some(ProjectRole::Viewer) => Action::ViewerRoleGiven,
        None => Action::ProjectRoleTaken,
    };
    record(transaction, change, action, person).await?;
    if was_named && !is_named {
        record(transaction, change, Action::ApproverRemoved, person).await?;
    }
    Ok(())
}

async fn name_approver(
    transaction: &mut Transaction<'_, Postgres>,
    change: &Change<'_>,
    person: Uuid,
    before: Option<(ProjectRole, bool)>,
) -> Result<(), Error> {
    let (_, is_named) = before.ok_or(Error::RoleNeeded)?;
    if is_named {
        return Ok(());
    }
    // The first name also names the Maintainers, so that it takes the right to approve from nobody.
    let named = sqlx::query_scalar(
        "UPDATE access.project_roles SET is_named_approver = true
         WHERE project_id = $1 AND (person_id = $2 OR (role = 'maintainer' AND NOT EXISTS (
             SELECT FROM access.project_roles AS other WHERE other.project_id = $1 AND other.is_named_approver
         )))
         RETURNING person_id",
    );
    let named: Vec<Uuid> = named
        .bind(change.project)
        .bind(person)
        .fetch_all(&mut **transaction)
        .await?;
    for person in named {
        record(transaction, change, Action::ApproverNamed, person).await?;
    }
    Ok(())
}

async fn remove_name(
    transaction: &mut Transaction<'_, Postgres>,
    change: &Change<'_>,
    person: Uuid,
    before: Option<(ProjectRole, bool)>,
) -> Result<(), Error> {
    let Some((role, is_named)) = before else {
        return Ok(());
    };
    if is_named {
        sqlx::query(
            "UPDATE access.project_roles SET is_named_approver = false
             WHERE project_id = $1 AND person_id = $2",
        )
        .bind(change.project)
        .bind(person)
        .execute(&mut **transaction)
        .await?;
        return record(transaction, change, Action::ApproverRemoved, person).await;
    }
    let are_approvers_named = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM access.project_roles WHERE project_id = $1 AND is_named_approver)",
    );
    let are_approvers_named: bool = are_approvers_named
        .bind(change.project)
        .fetch_one(&mut **transaction)
        .await?;
    if can_approve(role, is_named, are_approvers_named) {
        return Err(Error::ApproverByRole);
    }
    Ok(())
}

async fn record(
    transaction: &mut Transaction<'_, Postgres>,
    change: &Change<'_>,
    action: Action,
    person: Uuid,
) -> Result<(), Error> {
    let subject = Subject::PersonInProject {
        person,
        project: change.project,
        project_name: change.project_name,
    };
    Ok(audit::record(transaction, action, change.by, subject).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Story 3.1 uses this rule for the check of a caller.
    #[test]
    fn named_people_approve_in_place_of_the_maintainers() {
        use ProjectRole::{Maintainer, Viewer};
        for (role, is_named, are_named, expected) in [
            (Maintainer, false, false, true),
            (Viewer, false, false, false),
            (Maintainer, true, true, true),
            (Viewer, true, true, true),
            (Maintainer, false, true, false),
            (Viewer, false, true, false),
        ] {
            let is_approver = can_approve(role, is_named, are_named);
            assert_eq!(is_approver, expected, "{role:?} {is_named} {are_named}");
        }
    }
}
