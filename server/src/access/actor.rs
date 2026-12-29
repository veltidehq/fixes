//! Who asks, and what this person may do now. Each module may use it, also one that knows no sessions.

use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// The role of a person in one Project. A later one also permits all that an earlier one does.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case", try_from = "String")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ProjectRole {
    Viewer,
    Maintainer,
}

/// NOTE: not the enum of serde, because that one also reads `{"viewer": null}`.
impl TryFrom<String> for ProjectRole {
    type Error = &'static str;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        match name.as_str() {
            "viewer" => Ok(Self::Viewer),
            "maintainer" => Ok(Self::Maintainer),
            _ => Err("no role in a Project"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleInProject {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

/// The Projects that a person may know about. Each other one does not exist for this person.
#[derive(Debug, PartialEq)]
pub enum VisibleProjects {
    All,
    Only(Vec<Uuid>),
}

/// The person who asks, with the roles at the start of this request. The role check puts it into each request.
#[derive(Clone)]
pub struct Actor {
    pub id: Uuid,
    pub name: String,
    pub is_admin: bool,
    pub project_roles: Vec<RoleInProject>,
}

impl Actor {
    /// The own role, which an Admin does not need.
    fn role_in(&self, project: Uuid) -> Option<ProjectRole> {
        let mut roles = self.project_roles.iter();
        let own = roles.find(|one| one.project_id == project);
        own.map(|one| one.role)
    }

    pub fn has_role(&self, project: Uuid, lowest: ProjectRole) -> bool {
        self.is_admin || self.role_in(project).is_some_and(|role| role >= lowest)
    }

    pub fn visible_projects(&self) -> VisibleProjects {
        if self.is_admin {
            return VisibleProjects::All;
        }
        VisibleProjects::Only(
            self.project_roles
                .iter()
                .map(|one| one.project_id)
                .collect(),
        )
    }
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

/// The same for at least the role `lowest` in this Project, which each Admin has.
pub async fn has_still_role(
    transaction: &mut Transaction<'_, Postgres>,
    person: Uuid,
    project: Uuid,
    lowest: ProjectRole,
) -> Result<bool, sqlx::Error> {
    if is_still_admin(transaction, person).await? {
        return Ok(true);
    }
    let role = sqlx::query_scalar(
        "SELECT role FROM access.project_roles WHERE project_id = $1 AND person_id = $2 FOR SHARE",
    );
    let role: Option<ProjectRole> = role
        .bind(project)
        .bind(person)
        .fetch_optional(&mut **transaction)
        .await?;
    Ok(role.is_some_and(|role| role >= lowest))
}

/// One of each role, each in a Project of its own.
#[cfg(test)]
pub fn examples() -> Vec<RoleInProject> {
    [ProjectRole::Viewer, ProjectRole::Maintainer]
        .map(|role| RoleInProject {
            project_id: Uuid::now_v7(),
            role,
        })
        .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_admin_sees_a_project_without_an_own_role() {
        let roles = examples();
        let own: Vec<_> = roles.iter().map(|one| one.project_id).collect();
        for (is_admin, project_roles, expected) in [
            (true, vec![], VisibleProjects::All),
            (true, roles.clone(), VisibleProjects::All),
            (false, roles, VisibleProjects::Only(own)),
            (false, vec![], VisibleProjects::Only(vec![])),
        ] {
            let actor = Actor {
                id: Uuid::now_v7(),
                name: "Ada Lovelace".to_owned(),
                is_admin,
                project_roles,
            };
            assert_eq!(actor.visible_projects(), expected);
        }
    }
}
