//! Reads the entries from PostgreSQL. The list and the file ask the same question.

use std::time::Duration;

use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::filter::{Cursor, Filter};
use crate::access::Error;
use crate::access::people::{ANSWER_LIMIT, LOCK_LIMIT, within};

const PAGE_SIZE: usize = 25;
/// The largest number of entries in one file, which Fixes makes in memory.
const FILE_SIZE: usize = 50_000;
// The web interface waits 15 s for a file, and the check of the session can need 2 s before this.
const FILE_LIMIT: Duration = Duration::from_secs(10);
// NOTE: PostgreSQL stops first, because a question that goes on after Fixes gave up keeps its connection.
const FILE_QUESTION_LIMIT: Duration = Duration::from_secs(9);
const _: () = assert!(FILE_QUESTION_LIMIT.as_millis() < FILE_LIMIT.as_millis());

/// A person as an entry keeps it.
#[derive(Debug, Serialize)]
pub struct Party {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuditEntry {
    pub id: Uuid,
    /// In UTC, the same text in the list and in the file.
    pub created_at: String,
    pub action: String,
    pub person: Party,
    /// `None` for a change that is not about a person.
    pub subject: Option<Party>,
}

#[derive(Serialize)]
pub struct AuditPage {
    audit_entries: Vec<AuditEntry>,
    people: Vec<Party>,
    next_cursor: Option<String>,
}

#[derive(FromRow)]
struct Row {
    id: Uuid,
    created_at: jiff_sqlx::Timestamp,
    action: String,
    person_id: Uuid,
    person_name: String,
    person_email: Option<String>,
    subject_id: Option<Uuid>,
    subject_name: Option<String>,
    subject_email: Option<String>,
}

impl From<Row> for AuditEntry {
    fn from(row: Row) -> Self {
        // The database refuses half a person.
        let subject = row.subject_id.zip(row.subject_name);
        Self {
            id: row.id,
            created_at: format!("{:.6}", Timestamp::from(row.created_at)),
            action: row.action,
            person: Party {
                id: row.person_id,
                name: row.person_name,
                email: row.person_email,
            },
            subject: subject.map(|(id, name)| Party {
                id,
                name,
                email: row.subject_email,
            }),
        }
    }
}

/// The page after the cursor, and each person who has an entry.
pub async fn list(
    pool: &PgPool,
    filter: &Filter,
    after: Option<Cursor>,
) -> Result<AuditPage, Error> {
    let question = async {
        let mut transaction = begin_reading(pool, LOCK_LIMIT).await?;
        // One row more than the page has, which says whether there is a next page.
        let rows = matching(&mut transaction, filter, after, PAGE_SIZE + 1).await?;
        Ok((rows, people(&mut transaction).await?))
    };
    let (mut rows, people) = within(ANSWER_LIMIT, question).await?;
    let has_next = rows.len() > PAGE_SIZE;
    rows.truncate(PAGE_SIZE);
    let next_cursor = rows.last().filter(|_| has_next).map(|row| {
        let (created_at, id) = (row.created_at.into(), row.id);
        Cursor { created_at, id }.write()
    });
    Ok(AuditPage {
        audit_entries: rows.into_iter().map(AuditEntry::from).collect(),
        people,
        next_cursor,
    })
}

/// Each entry that matches. Refuses more than one file can have, and never gives only a part.
pub async fn all(pool: &PgPool, filter: &Filter) -> Result<Vec<AuditEntry>, Error> {
    let question = async {
        let mut transaction = begin_reading(pool, FILE_QUESTION_LIMIT).await?;
        matching(&mut transaction, filter, None, FILE_SIZE + 1).await
    };
    let rows = within(FILE_LIMIT, question).await?;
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
        "SELECT id, created_at, action, person_id, person_name, person_email,
                subject_id, subject_name, subject_email
         FROM access.audit_entries
         WHERE ($1::uuid IS NULL OR person_id = $1)
           AND ($2::text[] IS NULL OR action = ANY ($2))
           AND ($3::timestamptz IS NULL OR created_at >= $3)
           AND ($4::timestamptz IS NULL OR created_at < $4)
           AND ($5::timestamptz IS NULL OR (created_at, id) < ($5, $6::uuid))
         ORDER BY created_at DESC, id DESC LIMIT $7",
    )
    .bind(filter.person)
    .bind(filter.actions.as_deref())
    .bind(filter.from.map(ToSqlx::to_sqlx))
    .bind(filter.until.map(ToSqlx::to_sqlx))
    .bind(after.map(|cursor| cursor.created_at.to_sqlx()))
    .bind(after.map(|cursor| cursor.id))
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
             FROM access.audit_entries ORDER BY person_id, created_at DESC, id DESC
         ) AS newest ORDER BY lower(person_name), person_name, person_id",
    )
    .fetch_all(&mut **transaction)
    .await?;
    let party = |(id, name, email)| Party { id, name, email };
    Ok(people.into_iter().map(party).collect())
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
#[cfg(test)]
pub fn answer_examples() -> Vec<(&'static str, serde_json::Value)> {
    let row = |email: Option<&str>| Row {
        id: Uuid::now_v7(),
        created_at: Timestamp::now().to_sqlx(),
        action: super::Action::RoleGiven.name().to_owned(),
        person_id: Uuid::now_v7(),
        person_name: "Ada Lovelace".to_owned(),
        person_email: email.map(str::to_owned),
        subject_id: email.map(|_| Uuid::now_v7()),
        subject_name: email.map(|_| "Grace Hopper".to_owned()),
        subject_email: None,
    };
    let page = |email: Option<&str>, next_cursor: Option<&str>| AuditPage {
        audit_entries: vec![row(email).into()],
        people: vec![AuditEntry::from(row(email)).person],
        next_cursor: next_cursor.map(str::to_owned),
    };
    let pages = [
        page(None, None),
        page(Some("ada@example.com"), Some("a-cursor")),
    ];
    pages
        .iter()
        .map(|page| ("AuditPage", serde_json::json!(page)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_has_the_person_the_subject_and_a_time_with_6_digits() {
        let (ada, grace) = (Uuid::now_v7(), Uuid::now_v7());
        let row = |subject: Option<Uuid>| Row {
            id: Uuid::nil(),
            created_at: Timestamp::constant(1_583_841_600, 0).to_sqlx(),
            action: "role_given".to_owned(),
            person_id: ada,
            person_name: "Ada Lovelace".to_owned(),
            person_email: Some("ada@example.com".to_owned()),
            subject_id: subject,
            subject_name: subject.map(|_| "Grace Hopper".to_owned()),
            subject_email: subject.map(|_| "grace@example.com".to_owned()),
        };
        let party = |id, name, email| serde_json::json!({"id": id, "name": name, "email": email});
        let grace_party = party(grace, "Grace Hopper", "grace@example.com");
        for (subject, expected) in [(Some(grace), grace_party), (None, serde_json::Value::Null)] {
            let entry = serde_json::json!(AuditEntry::from(row(subject)));
            assert_eq!(entry["created_at"], "2020-03-10T12:00:00.000000Z");
            assert_eq!(
                entry["person"],
                party(ada, "Ada Lovelace", "ada@example.com")
            );
            assert_eq!(entry["subject"], expected);
        }
    }
}
