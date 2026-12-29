//! The list of people with its search, and the change of the role Admin.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::Error;
use super::actor::is_still_admin;
use super::audit::limits::{begin, in_time};
use super::audit::{self, Action, Subject};
use super::people::{Person, lock_people};

pub const PAGE_SIZE: usize = 25;
const SEARCH_SIGNS: usize = 100;

/// The place of a person in a list with one role first, then the newest ID. The first role is Admin in the
/// install, and Maintainer in a Project.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
pub struct Cursor {
    pub has_first_role: bool,
    pub id: Uuid,
}

impl TryFrom<String> for Cursor {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::read(&text).ok_or("no cursor of Fixes")
    }
}

impl Cursor {
    pub fn write(self) -> String {
        let mut bytes = vec![u8::from(self.has_first_role)];
        bytes.extend(self.id.as_bytes());
        URL_SAFE_NO_PAD.encode(bytes)
    }

    fn read(text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        let (role, id) = bytes.split_first()?;
        let has_first_role = match role {
            0 => false,
            1 => true,
            _ => return None,
        };
        let id = Uuid::from_slice(id).ok()?;
        Some(Self { has_first_role, id })
    }
}

#[derive(Serialize)]
pub struct PeoplePage {
    pub people: Vec<Person>,
    pub next_cursor: Option<String>,
}

/// The query of the list. Without a field, it leaves nobody out.
#[derive(Deserialize)]
pub struct PeopleQuery {
    cursor: Option<Cursor>,
    search: Option<Search>,
    /// Only people who can get a role in this Project.
    without_role_in: Option<Uuid>,
}

/// A part of a name or of an address. PostgreSQL has no text with the sign NUL.
#[derive(Deserialize)]
#[serde(try_from = "String")]
struct Search(String);

impl TryFrom<String> for Search {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let is_good = (1..=SEARCH_SIGNS).contains(&text.chars().count()) && !text.contains('\0');
        is_good.then_some(Self(text)).ok_or("no search")
    }
}

/// The people after the cursor who match. Without `without_role_in`, also the ones of an earlier provider.
pub async fn list(pool: &PgPool, query: PeopleQuery, issuer: &str) -> Result<PeoplePage, Error> {
    // One row more than the page has, which says whether there is a next page.
    let limit = i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX);
    let people = async {
        let mut transaction = begin(pool, "BEGIN READ ONLY").await?;
        // ponytail: no index has this order or finds a part of a name, so each page reads all people. Add one on
        // (is_admin, id) if the list gets slow.
        // NOTE: the collation, because a database with the locale C knows only the small letters of ASCII.
        sqlx::query_as(
            "SELECT id, name, email, is_admin FROM access.people
             WHERE ($1::boolean IS NULL OR (is_admin, id) < ($1, $2))
                 AND ($4::text IS NULL
                     OR strpos(lower(name COLLATE pg_c_utf8), lower($4 COLLATE pg_c_utf8)) > 0
                     OR strpos(lower(email COLLATE pg_c_utf8), lower($4 COLLATE pg_c_utf8)) > 0)
                 AND ($5::uuid IS NULL OR (issuer = $6 AND NOT EXISTS (
                     SELECT FROM access.project_roles AS own
                     WHERE own.project_id = $5 AND own.person_id = people.id
                 )))
             ORDER BY is_admin DESC, id DESC LIMIT $3",
        )
        .bind(query.cursor.map(|cursor| cursor.has_first_role))
        .bind(query.cursor.map(|cursor| cursor.id))
        .bind(limit)
        .bind(query.search.map(|search| search.0))
        .bind(query.without_role_in)
        .bind(issuer)
        .fetch_all(&mut *transaction)
        .await
    };
    let mut people: Vec<Person> = in_time::<_, sqlx::Error>(people).await??;
    let has_next = people.len() > PAGE_SIZE;
    people.truncate(PAGE_SIZE);
    let last = people.last().filter(|_| has_next);
    let next_cursor = last.map(|person| {
        let (has_first_role, id) = (person.is_admin, person.id);
        Cursor { has_first_role, id }.write()
    });
    Ok(PeoplePage {
        people,
        next_cursor,
    })
}

pub struct Change<'a> {
    /// The person who asks.
    pub by: Uuid,
    /// `None` when the request names nobody who can exist.
    pub person: Option<Uuid>,
    pub is_admin: bool,
    /// The configured provider. Only its people can sign in again.
    pub issuer: &'a str,
}

/// Gives or takes the role Admin. Gives the person after the change.
pub async fn change(pool: &PgPool, change: Change<'_>) -> Result<Person, Error> {
    let in_transaction = async {
        let mut transaction = begin(pool, "BEGIN").await?;
        // A refusal wrote nothing, so the end of `transaction` only gives the lock back.
        let changed = change_in(&mut transaction, change).await?;
        transaction.commit().await?;
        Ok(changed)
    };
    in_time(in_transaction).await?
}

async fn change_in(
    transaction: &mut Transaction<'_, Postgres>,
    change: Change<'_>,
) -> Result<Person, Error> {
    // The lock of the sign-in: two changes at the same time must not both see the other Admin.
    lock_people(transaction).await?;
    // This request perhaps waited for the lock while another one took the role.
    if !is_still_admin(transaction, change.by).await? {
        return Err(Error::Forbidden);
    }
    let person: Option<Person> =
        sqlx::query_as("SELECT id, name, email, is_admin FROM access.people WHERE id = $1")
            .bind(change.person)
            .fetch_optional(&mut **transaction)
            .await?;
    let Some(person) = person else {
        return Err(Error::NotFound);
    };
    if person.is_admin == change.is_admin {
        return Ok(person);
    }
    if !change.is_admin {
        let has_another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM access.people WHERE is_admin AND issuer = $1 AND id <> $2)",
        )
        .bind(change.issuer)
        .bind(person.id)
        .fetch_one(&mut **transaction)
        .await?;
        if !has_another {
            return Err(Error::LastAdmin);
        }
    }
    let changed = sqlx::query_as(
        "UPDATE access.people SET is_admin = $2 WHERE id = $1 RETURNING id, name, email, is_admin",
    )
    .bind(person.id)
    .bind(change.is_admin)
    .fetch_one(&mut **transaction)
    .await?;
    let action = if change.is_admin {
        Action::RoleGiven
    } else {
        Action::RoleTaken
    };
    audit::record(transaction, action, change.by, Subject::Person(person.id)).await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_a_role_and_an_id_and_nothing_else() {
        for has_first_role in [true, false] {
            let id = Uuid::now_v7();
            let cursor = Cursor { has_first_role, id };
            assert_eq!(Cursor::read(&cursor.write()), Some(cursor));
        }
        let of_bytes = |role: u8, length: usize| {
            let bytes = [vec![role], vec![7; length]].concat();
            Cursor::read(&URL_SAFE_NO_PAD.encode(bytes))
        };
        assert!(of_bytes(1, 16).is_some());
        for (role, length) in [(2, 16), (1, 15), (1, 17), (1, 0)] {
            assert_eq!(of_bytes(role, length), None, "{role} {length}");
        }
        for text in ["", "x", "not a cursor", "%", "null"] {
            assert_eq!(Cursor::read(text), None, "{text}");
        }
    }
}
