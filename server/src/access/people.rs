//! People and their sessions in PostgreSQL.

use aws_lc_rs::{digest, rand};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::Error;
use super::actor::{Actor, RoleInProject};
use super::audit::limits::{begin, in_time};
use super::audit::{self, Action, Subject};
use super::provider::Identity;

/// A person as the API shows it.
#[derive(Clone, Debug, FromRow, Serialize)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub is_admin: bool,
}

/// The person of a session, who also learns the own roles.
#[derive(Clone, Serialize)]
pub struct Me {
    #[serde(flatten)]
    pub person: Person,
    /// In the order of the Project IDs.
    pub project_roles: Vec<RoleInProject>,
}

/// The session of a request, with the roles at its start.
#[derive(Clone)]
pub struct Session {
    pub(super) me: Me,
    token_hash: Vec<u8>,
}

impl Session {
    /// The person who asks, for the modules that do not know sessions.
    pub fn actor(&self) -> Actor {
        let person = &self.me.person;
        Actor {
            id: person.id,
            name: person.name.clone(),
            is_admin: person.is_admin,
            project_roles: self.me.project_roles.clone(),
        }
    }

    /// A session without a database, for the tests of the role check.
    #[cfg(test)]
    pub fn of_a_person(is_admin: bool) -> Self {
        Self::with_roles(is_admin, &[])
    }

    /// The same with roles in Projects: the ID of each Project, and `maintainer` or `viewer`.
    #[cfg(test)]
    pub fn with_roles(is_admin: bool, roles: &[(Uuid, &str)]) -> Self {
        let person = Person {
            id: Uuid::now_v7(),
            name: "Ada Lovelace".to_owned(),
            email: Some("ada@example.com".to_owned()),
            is_admin,
        };
        let in_project = |(project_id, role): &(Uuid, &str)| RoleInProject {
            project_id: *project_id,
            role: super::actor::ProjectRole::try_from((*role).to_owned()).unwrap(),
        };
        let project_roles = roles.iter().map(in_project).collect();
        Self {
            me: Me {
                person,
                project_roles,
            },
            token_hash: hash("a-secret"),
        }
    }
}

fn hash(secret: &str) -> Vec<u8> {
    let hash = digest::digest(&digest::SHA256, secret.as_bytes());
    hash.as_ref().to_vec()
}

/// Saves the person and starts a session. Gives the secret of the session, which only the browser keeps.
pub async fn sign_in(
    pool: &PgPool,
    identity: &Identity,
    first_admin: &str,
) -> Result<String, Error> {
    let mut secret = [0; 32];
    rand::fill(&mut secret).map_err(|_| Error::Random)?;
    let secret = URL_SAFE_NO_PAD.encode(secret);
    let is_named = is_first_admin(identity, first_admin);
    in_time(save(pool, identity, is_named, hash(&secret))).await??;
    Ok(secret)
}

/// An address counts only when the provider verified it, because some providers let a person type any address.
fn is_first_admin(identity: &Identity, first_admin: &str) -> bool {
    if !first_admin.contains('@') {
        return identity.subject == first_admin;
    }
    // ASCII only, because Unicode has other letters whose small letter is an ASCII one.
    let is_same = |email: &String| email.eq_ignore_ascii_case(first_admin);
    let is_named = identity.email.as_ref().is_some_and(is_same);
    if is_named && !identity.is_email_verified {
        // The person sees "No role" and the operator needs the cause. The README says what to do.
        tracing::warn!("the provider did not verify the address in FIXES_FIRST_ADMIN");
    }
    is_named && identity.is_email_verified
}

async fn save(
    pool: &PgPool,
    identity: &Identity,
    is_named: bool,
    token_hash: Vec<u8>,
) -> Result<(), sqlx::Error> {
    // Each sign-in needs the limit of a lock, because a new row waits for `lock_people` too.
    let mut transaction = begin(pool, "BEGIN").await?;
    if is_named {
        // Two people who match at the same time must not both become Admin.
        // ponytail: this locks the whole table also when an Admin exists. Ask for one first if sign-ins wait.
        lock_people(&mut transaction).await?;
    }
    let person: Uuid = sqlx::query_scalar(
        "INSERT INTO access.people (id, issuer, subject, name, email) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (issuer, subject) DO UPDATE
         SET name = excluded.name, email = excluded.email, last_sign_in_at = now()
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(&identity.issuer)
    .bind(&identity.subject)
    .bind(&identity.name)
    .bind(&identity.email)
    .fetch_one(&mut *transaction)
    .await?;
    if is_named {
        let given = sqlx::query(
            "UPDATE access.people SET is_admin = true
             WHERE id = $1 AND NOT EXISTS (SELECT FROM access.people WHERE is_admin)",
        )
        .bind(person)
        .execute(&mut *transaction)
        .await?;
        if given.rows_affected() == 1 {
            audit::record(
                &mut transaction,
                Action::FirstAdminNamed,
                person,
                Subject::Person(person),
            )
            .await?;
        }
    }
    sqlx::query("DELETE FROM access.sessions WHERE expires_at <= now()")
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "INSERT INTO access.sessions (id, person_id, token_hash, expires_at)
         VALUES ($1, $2, $3, now() + interval '12 hours')",
    )
    .bind(Uuid::now_v7())
    .bind(person)
    .bind(token_hash)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await
}

/// Until the end of the transaction, no other one that needs this lock goes on.
pub async fn lock_people(transaction: &mut Transaction<'_, Postgres>) -> Result<(), sqlx::Error> {
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// A person with the roles as JSON, so that one question gives one row.
#[derive(FromRow)]
struct Found {
    #[sqlx(flatten)]
    person: Person,
    project_roles: String,
}

/// The session with this secret, if it did not end. The roles are the ones of this moment.
pub async fn find_session(pool: &PgPool, secret: &str) -> Result<Option<Session>, Error> {
    let token_hash = hash(secret);
    let found = sqlx::query_as(
        "SELECT people.id, people.name, people.email, people.is_admin,
             coalesce(
                 json_agg(json_build_object('project_id', own.project_id, 'role', own.role) ORDER BY own.project_id)
                     FILTER (WHERE own.project_id IS NOT NULL),
                 '[]'
             )::text AS project_roles
         FROM access.sessions JOIN access.people ON people.id = sessions.person_id
         LEFT JOIN access.project_roles AS own ON own.person_id = people.id
         WHERE sessions.token_hash = $1 AND sessions.expires_at > now()
         GROUP BY people.id",
    )
    .bind(&token_hash)
    .fetch_optional(pool);
    let found: Option<Found> = in_time(found).await??;
    let Some(Found {
        person,
        project_roles,
    }) = found
    else {
        return Ok(None);
    };
    // Never a person without the roles, because then a Project would look as if it is gone.
    let project_roles = serde_json::from_str(&project_roles)
        .map_err(|_| Error::Database("a role in a Project is not readable".to_owned()))?;
    let me = Me {
        person,
        project_roles,
    };
    Ok(Some(Session { me, token_hash }))
}

pub async fn end_session(pool: &PgPool, session: &Session) -> Result<(), Error> {
    let delete = sqlx::query("DELETE FROM access.sessions WHERE token_hash = $1")
        .bind(&session.token_hash)
        .execute(pool);
    in_time(delete).await??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::Log;
    use super::*;

    #[test]
    fn the_database_gets_the_sha_256_of_a_session_secret() {
        // The example "abc" of FIPS 180-4.
        let expected = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(hash("abc"), expected);
    }

    #[test]
    fn only_a_verified_address_or_the_exact_subject_names_the_first_admin() {
        let (address, subject) = ("Ada@Example.com", "subject-of-ada");
        let (kelvin, long_s) = ("\u{212A}ate@example.com", "\u{17F}am@example.com");
        for (setting, person, email, is_email_verified, expected) in [
            (address, "s-1", Some("Ada@Example.com"), true, true),
            (address, "s-1", Some("ADA@example.com"), true, true),
            (address, "s-1", Some("ada@example.com"), false, false),
            (address, "s-1", Some("grace@example.com"), true, false),
            (address, "s-1", None, false, false),
            // Not ASCII letters: the small letter of the Kelvin sign is `k`, the capital of the long s is `S`.
            ("kate@example.com", "s-1", Some(kelvin), true, false),
            ("sam@example.com", "s-1", Some(long_s), true, false),
            (address, address, Some("grace@example.com"), true, false),
            (subject, subject, None, false, true),
            (subject, "Subject-Of-Ada", None, false, false),
            (subject, "s-1", Some(subject), true, false),
        ] {
            let identity = Identity {
                issuer: "https://accounts.example".to_owned(),
                subject: person.to_owned(),
                name: subject.to_owned(),
                email: email.map(str::to_owned),
                is_email_verified,
            };
            let log = Log::default();
            let is_named = tracing::subscriber::with_default(log.subscriber(), || {
                is_first_admin(&identity, setting)
            });
            assert_eq!(is_named, expected, "{setting} {identity:?}");
            // The README sends the operator to this line, and only here does it help.
            let is_same_but_not_verified = email == Some("ada@example.com");
            let is_said = log
                .text()
                .contains("the provider did not verify the address");
            assert_eq!(is_said, is_same_but_not_verified, "{setting} {identity:?}");
            let text = log.text().to_ascii_lowercase();
            assert!(!text.contains("ada@example.com"), "{text}");
        }
    }
}
