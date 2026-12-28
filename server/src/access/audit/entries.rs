//! Reads the entries from PostgreSQL. The list and the file ask the same question.

use std::time::Duration;

use jiff_sqlx::ToSqlx;
use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::entry::{AuditEntry, AuditProject, Party, Row};
use super::filter::{Cursor, Filter};
use super::limits::{LOCK_LIMIT, in_time, within};
use crate::access::Error;

const PAGE_SIZE: usize = 25;
/// The largest number of entries in one file, which Fixes makes in memory.
const FILE_SIZE: usize = 50_000;
// The web interface waits 15 s for a file, and the check of the session can need 2 s before this.
const FILE_LIMIT: Duration = Duration::from_secs(10);
// NOTE: PostgreSQL stops first, because a question that goes on after Fixes gave up keeps its connection.
const FILE_QUESTION_LIMIT: Duration = Duration::from_secs(9);
const _: () = assert!(FILE_QUESTION_LIMIT.as_millis() < FILE_LIMIT.as_millis());

#[derive(Serialize)]
pub struct AuditPage {
    audit_entries: Vec<AuditEntry>,
    people: Vec<Party>,
    projects: Vec<AuditProject>,
    next_cursor: Option<String>,
}

/// The page after the cursor, and each person and each Project that has an entry.
pub async fn list(
    pool: &PgPool,
    filter: &Filter,
    after: Option<Cursor>,
) -> Result<AuditPage, Error> {
    let question = async {
        let mut transaction = begin_reading(pool, LOCK_LIMIT).await?;
        // One row more than the page has, which says whether there is a next page.
        let rows = matching(&mut transaction, filter, after, PAGE_SIZE + 1).await?;
        let people = people(&mut transaction).await?;
        Ok::<_, sqlx::Error>((rows, people, projects(&mut transaction).await?))
    };
    let (mut rows, people, projects) = in_time(question).await??;
    let has_next = rows.len() > PAGE_SIZE;
    rows.truncate(PAGE_SIZE);
    let next_cursor = rows.last().filter(|_| has_next).map(|row| {
        let (created_at, id) = (row.created_at.into(), row.id);
        Cursor { created_at, id }.write()
    });
    Ok(AuditPage {
        audit_entries: rows.into_iter().map(AuditEntry::from).collect(),
        people,
        projects,
        next_cursor,
    })
}

/// Each entry that matches. Refuses more than one file can have, and never gives only a part.
pub async fn all(pool: &PgPool, filter: &Filter) -> Result<Vec<AuditEntry>, Error> {
    let question = async {
        let mut transaction = begin_reading(pool, FILE_QUESTION_LIMIT).await?;
        matching(&mut transaction, filter, None, FILE_SIZE + 1).await
    };
    let rows = within(FILE_LIMIT, question).await??;
    if rows.len() > FILE_SIZE {
        return Err(Error::TooManyEntries);
    }
    Ok(rows.into_iter().map(AuditEntry::from).collect())
}

/// Starts a transaction in which PostgreSQL stops each question after `limit`, also one that waits for a lock.
async fn begin_reading(
    pool: &PgPool,
    limit: Duration,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    // As SET LOCAL, which takes no parameter.
    sqlx::query("SELECT set_config('statement_timeout', $1, true)")
        .bind(format!("{}ms", limit.as_millis()))
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// The only question for entries, so the list and the file cannot differ. The newest first.
async fn matching(
    transaction: &mut Transaction<'_, Postgres>,
    filter: &Filter,
    after: Option<Cursor>,
    limit: usize,
) -> Result<Vec<Row>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, created_at, action, person_id, person_name, person_email, run_id,
                subject_kind, subject_id, subject_name, subject_email, project_id, project_name
         FROM access.audit_entries
         WHERE ($1::uuid IS NULL OR person_id = $1)
           AND ($2::text[] IS NULL OR action = ANY ($2))
           AND ($3::timestamptz IS NULL OR created_at >= $3)
           AND ($4::timestamptz IS NULL OR created_at < $4)
           AND ($5::timestamptz IS NULL OR (created_at, id) < ($5, $6::uuid))
           AND ($7::uuid IS NULL OR project_id = $7)
         ORDER BY created_at DESC, id DESC LIMIT $8",
    )
    .bind(filter.person)
    .bind(filter.actions.as_deref())
    .bind(filter.from.map(ToSqlx::to_sqlx))
    .bind(filter.until.map(ToSqlx::to_sqlx))
    .bind(after.map(|cursor| cursor.created_at.to_sqlx()))
    .bind(after.map(|cursor| cursor.id))
    .bind(filter.project)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .fetch_all(&mut **transaction)
    .await
}

/// Each person who did something, one time, with the name and address of the newest entry.
// ponytail: this reads the whole table for each page, 1.3 s for a million entries, and an index does not help.
// Then `record` must keep these people in a table of their own.
async fn people(transaction: &mut Transaction<'_, Postgres>) -> Result<Vec<Party>, sqlx::Error> {
    let people: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT person_id, person_name, person_email FROM (
             SELECT DISTINCT ON (person_id) person_id, person_name, person_email
             FROM access.audit_entries WHERE person_id IS NOT NULL
             ORDER BY person_id, created_at DESC, id DESC
         ) AS newest ORDER BY lower(person_name), person_name, person_id",
    )
    .fetch_all(&mut **transaction)
    .await?;
    let party = |(id, name, email)| Party { id, name, email };
    Ok(people.into_iter().map(party).collect())
}

/// Each Project that has an entry, one time, with the name of the newest entry.
// ponytail: this reads the whole table too, with the same limit and the same way out as `people`.
async fn projects(
    transaction: &mut Transaction<'_, Postgres>,
) -> Result<Vec<AuditProject>, sqlx::Error> {
    let projects: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT project_id, project_name FROM (
             SELECT DISTINCT ON (project_id) project_id, project_name
             FROM access.audit_entries WHERE project_id IS NOT NULL
             ORDER BY project_id, created_at DESC, id DESC
         ) AS newest ORDER BY lower(project_name), project_name, project_id",
    )
    .fetch_all(&mut **transaction)
    .await?;
    let project = |(id, name)| AuditProject { id, name };
    Ok(projects.into_iter().map(project).collect())
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
#[cfg(test)]
pub fn answer_examples() -> Vec<(&'static str, serde_json::Value)> {
    use super::entry::{row_of_a_person, row_of_a_run};

    let ada = Some("ada@example.com");
    let entries: Vec<AuditEntry> = [
        row_of_a_person(ada, Some("person")),
        row_of_a_person(None, None),
        row_of_a_person(ada, Some("project")),
        row_of_a_run(Uuid::now_v7()),
    ]
    .map(AuditEntry::from)
    .into();
    let people = [ada, None].map(|email| AuditEntry::from(row_of_a_person(email, None)).person);
    let project = AuditEntry::from(row_of_a_run(Uuid::now_v7())).project;
    let whole = AuditPage {
        audit_entries: entries,
        people: people.into_iter().flatten().collect(),
        projects: project.into_iter().collect(),
        next_cursor: Some("a-cursor".to_owned()),
    };
    let empty = AuditPage {
        audit_entries: Vec::new(),
        people: Vec::new(),
        projects: Vec::new(),
        next_cursor: None,
    };
    [whole, empty]
        .iter()
        .map(|page| ("AuditPage", serde_json::json!(page)))
        .collect()
}
