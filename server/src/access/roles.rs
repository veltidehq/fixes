//! The list of people, and the change of the role Admin.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::Error;
use super::audit::{self, Action};
use super::people::{Person, begin, in_time, lock_people};

const PAGE_SIZE: usize = 25;

/// The place of a person in the list: Admins first, then the newest ID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    is_admin: bool,
    id: Uuid,
}

impl Cursor {
    fn of(person: &Person) -> Self {
        Self {
            is_admin: person.is_admin,
            id: person.id,
        }
    }

    fn write(self) -> String {
        let mut bytes = vec![u8::from(self.is_admin)];
        bytes.extend(self.id.as_bytes());
        URL_SAFE_NO_PAD.encode(bytes)
    }

    pub fn read(text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
        let (role, id) = bytes.split_first()?;
        let is_admin = match role {
            0 => false,
            1 => true,
            _ => return None,
        };
        let id = Uuid::from_slice(id).ok()?;
        Some(Self { is_admin, id })
    }
}

#[derive(Serialize)]
pub struct PeoplePage {
    pub people: Vec<Person>,
    pub next_cursor: Option<String>,
}

/// The people after the cursor, also the ones of an earlier provider.
pub async fn list(pool: &PgPool, after: Option<Cursor>) -> Result<PeoplePage, Error> {
    // One row more than the page has, which says whether there is a next page.
    let limit = i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX);
    // ponytail: no index has this order, so each page sorts all people. Add one on (is_admin, id) if the list gets slow.
    let people = sqlx::query_as(
        "SELECT id, name, email, is_admin FROM access.people
         WHERE $1::boolean IS NULL OR (is_admin, id) < ($1, $2)
         ORDER BY is_admin DESC, id DESC LIMIT $3",
    )
    .bind(after.map(|cursor| cursor.is_admin))
    .bind(after.map(|cursor| cursor.id))
    .bind(limit)
    .fetch_all(pool);
    let mut people: Vec<Person> = in_time(people).await?;
    let has_next = people.len() > PAGE_SIZE;
    people.truncate(PAGE_SIZE);
    let last = people.last().filter(|_| has_next);
    let next_cursor = last.map(|person| Cursor::of(person).write());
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
        let mut transaction = begin(pool).await?;
        let outcome = change_in(&mut transaction, change).await?;
        // A refusal wrote nothing, so the end of `transaction` only gives the lock back.
        if outcome.is_ok() {
            transaction.commit().await?;
        }
        Ok(outcome)
    };
    in_time(in_transaction).await?
}

async fn change_in(
    transaction: &mut Transaction<'_, Postgres>,
    change: Change<'_>,
) -> Result<Result<Person, Error>, sqlx::Error> {
    // The lock of the sign-in: two changes at the same time must not both see the other Admin.
    lock_people(transaction).await?;
    // This request perhaps waited for the lock while another one took the role.
    let is_by_admin: Option<bool> =
        sqlx::query_scalar("SELECT is_admin FROM access.people WHERE id = $1")
            .bind(change.by)
            .fetch_optional(&mut **transaction)
            .await?;
    if is_by_admin != Some(true) {
        return Ok(Err(Error::Forbidden));
    }
    let person: Option<Person> =
        sqlx::query_as("SELECT id, name, email, is_admin FROM access.people WHERE id = $1")
            .bind(change.person)
            .fetch_optional(&mut **transaction)
            .await?;
    let Some(person) = person else {
        return Ok(Err(Error::NotFound));
    };
    if person.is_admin == change.is_admin {
        return Ok(Ok(person));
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
            return Ok(Err(Error::LastAdmin));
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
    audit::record(transaction, action, change.by, Some(person.id)).await?;
    Ok(Ok(changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_a_role_and_an_id_and_nothing_else() {
        for is_admin in [true, false] {
            let id = Uuid::now_v7();
            let cursor = Cursor { is_admin, id };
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
