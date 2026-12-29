//! The people with a role in a Project, page by page, and how many can approve there.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use super::can_approve;
use crate::access::Error;
use crate::access::actor::ProjectRole;
use crate::access::roles::{Cursor, PAGE_SIZE};

/// A person with a role in a Project, as the API shows it.
#[derive(Serialize)]
struct ProjectPerson {
    id: Uuid,
    name: String,
    email: Option<String>,
    role: ProjectRole,
    /// The rule of `can_approve`, not only the name.
    is_approver: bool,
}

#[derive(Serialize)]
pub struct ProjectPeoplePage {
    people: Vec<ProjectPerson>,
    are_approvers_named: bool,
    approver_count: i64,
    next_cursor: Option<String>,
}

/// The query of the list.
#[derive(Deserialize)]
pub struct PageQuery {
    cursor: Option<Cursor>,
}

#[derive(FromRow)]
struct Row {
    id: Uuid,
    name: String,
    email: Option<String>,
    role: ProjectRole,
    is_named_approver: bool,
}

/// The people after the cursor, Maintainers first. The caller knows that the Project exists, and gives a transaction
/// in which each question sees the same rows.
pub async fn list(
    transaction: &mut Transaction<'_, Postgres>,
    project: Uuid,
    query: PageQuery,
) -> Result<ProjectPeoplePage, Error> {
    let counts = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE is_named_approver), count(*) FILTER (WHERE role = 'maintainer')
         FROM access.project_roles WHERE project_id = $1",
    );
    let (named, maintainers): (i64, i64) =
        counts.bind(project).fetch_one(&mut **transaction).await?;
    // One row more than the page has, which says whether there is a next page.
    let limit = i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX);
    let rows = sqlx::query_as(
        "SELECT people.id, people.name, people.email, own.role, own.is_named_approver
         FROM access.project_roles AS own JOIN access.people ON people.id = own.person_id
         WHERE own.project_id = $1
             AND ($2::boolean IS NULL OR (own.role = 'maintainer', people.id) < ($2, $3))
         ORDER BY own.role = 'maintainer' DESC, people.id DESC LIMIT $4",
    );
    let mut rows: Vec<Row> = rows
        .bind(project)
        .bind(query.cursor.map(|cursor| cursor.has_first_role))
        .bind(query.cursor.map(|cursor| cursor.id))
        .bind(limit)
        .fetch_all(&mut **transaction)
        .await?;
    let has_next = rows.len() > PAGE_SIZE;
    rows.truncate(PAGE_SIZE);
    let next_cursor = rows.last().filter(|_| has_next).map(|row| {
        let (has_first_role, id) = (row.role == ProjectRole::Maintainer, row.id);
        Cursor { has_first_role, id }.write()
    });
    let are_approvers_named = named > 0;
    let person = |row: Row| ProjectPerson {
        is_approver: can_approve(row.role, row.is_named_approver, are_approvers_named),
        id: row.id,
        name: row.name,
        email: row.email,
        role: row.role,
    };
    Ok(ProjectPeoplePage {
        people: rows.into_iter().map(person).collect(),
        are_approvers_named,
        approver_count: if are_approvers_named {
            named
        } else {
            maintainers
        },
        next_cursor,
    })
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
#[cfg(test)]
pub fn answer_examples() -> Vec<(&'static str, serde_json::Value)> {
    let person = |role, email: Option<&str>| ProjectPerson {
        id: Uuid::now_v7(),
        name: "Grace Hopper".to_owned(),
        email: email.map(str::to_owned),
        role,
        is_approver: can_approve(role, false, false),
    };
    let page = |next_cursor: Option<&str>| ProjectPeoplePage {
        people: vec![
            person(ProjectRole::Maintainer, Some("grace@example.com")),
            person(ProjectRole::Viewer, None),
        ],
        are_approvers_named: false,
        approver_count: 1,
        next_cursor: next_cursor.map(str::to_owned),
    };
    [None, Some("a-cursor")]
        .map(|cursor| ("ProjectPeoplePage", serde_json::json!(page(cursor))))
        .to_vec()
}
