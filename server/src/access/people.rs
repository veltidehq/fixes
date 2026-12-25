//! People and their sessions in PostgreSQL.

use std::time::Duration;

use aws_lc_rs::{digest, rand};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use tokio::time::timeout;
use uuid::Uuid;

use super::Error;
use super::audit::{self, Action, Actor};
use super::provider::Identity;

// The web interface waits 5 s for an answer, and a request asks two times: for the session, then for its own data.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(2);
// NOTE: PostgreSQL waits on for a lock after Fixes gave up, and that keeps a connection. So this limit ends first.
pub const LOCK_LIMIT: Duration = Duration::from_millis(1500);
const _: () = assert!(LOCK_LIMIT.as_millis() < ANSWER_LIMIT.as_millis());

/// A person as the API shows it.
#[derive(Clone, Debug, FromRow, Serialize)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub is_admin: bool,
}

/// The session of a request.
#[derive(Clone)]
pub struct Session {
    pub(super) person: Person,
    token_hash: Vec<u8>,
}

impl Session {
    /// The role at the start of this request.
    pub fn is_admin(&self) -> bool {
        self.person.is_admin
    }

    /// The person who asks, for a module that writes entries of the audit record.
    pub fn actor(&self) -> Actor {
        Actor {
            id: self.person.id,
            name: self.person.name.clone(),
        }
    }

    /// A session without a database, for the tests of the role check.
    #[cfg(test)]
    pub fn of_a_person(is_admin: bool) -> Self {
        let person = Person {
            id: Uuid::now_v7(),
            name: "Ada Lovelace".to_owned(),
            email: Some("ada@example.com".to_owned()),
            is_admin,
        };
        Self {
            person,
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
    in_time(save(pool, identity, is_named, hash(&secret))).await?;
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
    let mut transaction = begin(pool).await?;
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
                Some(person),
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

/// Starts a transaction that writes people. Each sign-in needs its limit, because a new row waits for `lock_people` too.
pub async fn begin(pool: &PgPool) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    // As SET LOCAL, which takes no parameter.
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(format!("{}ms", LOCK_LIMIT.as_millis()))
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// Until the end of the transaction, no other one that needs this lock goes on.
pub async fn lock_people(transaction: &mut Transaction<'_, Postgres>) -> Result<(), sqlx::Error> {
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// The session with this secret, if it did not end. The role is the one of this moment.
pub async fn find_session(pool: &PgPool, secret: &str) -> Result<Option<Session>, Error> {
    let token_hash = hash(secret);
    let person = sqlx::query_as(
        "SELECT people.id, people.name, people.email, people.is_admin
         FROM access.sessions JOIN access.people ON people.id = sessions.person_id
         WHERE sessions.token_hash = $1 AND sessions.expires_at > now()",
    )
    .bind(&token_hash)
    .fetch_optional(pool);
    let person: Option<Person> = in_time(person).await?;
    Ok(person.map(|person| Session { person, token_hash }))
}

pub async fn end_session(pool: &PgPool, session: &Session) -> Result<(), Error> {
    let delete = sqlx::query("DELETE FROM access.sessions WHERE token_hash = $1")
        .bind(&session.token_hash)
        .execute(pool);
    in_time(delete).await?;
    Ok(())
}

pub async fn in_time<T>(answer: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, Error> {
    within(ANSWER_LIMIT, answer).await
}

/// Keeps the SQLSTATE and not the text of an error, because that text can have data of a person.
pub async fn within<T>(
    limit: Duration,
    answer: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, Error> {
    match timeout(limit, answer).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(sqlx::Error::Database(error))) => {
            let state = error.code().unwrap_or_default();
            Err(Error::Database(format!("SQLSTATE {state}")))
        }
        Ok(Err(sqlx::Error::RowNotFound)) => Err(Error::Database(
            "a row that must exist is missing".to_owned(),
        )),
        Ok(Err(_)) => Err(Error::Database("the connection failed".to_owned())),
        Err(_) => Err(Error::Database("no answer in time".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::error::Error as StdError;
    use std::fmt;

    use sqlx::error::{DatabaseError, ErrorKind};

    use super::super::tests::Log;
    use super::*;

    /// What PostgreSQL says when it refuses a statement, with data of a person in the text.
    #[derive(Debug)]
    struct Refusal;

    impl fmt::Display for Refusal {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.message())
        }
    }

    impl StdError for Refusal {}

    impl DatabaseError for Refusal {
        fn message(&self) -> &str {
            "Key (subject)=(subject-of-ada) already exists."
        }

        fn code(&self) -> Option<Cow<'_, str>> {
            Some("23505".into())
        }

        fn as_error(&self) -> &(dyn StdError + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn StdError + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn StdError + Send + Sync + 'static> {
            self
        }

        fn kind(&self) -> ErrorKind {
            ErrorKind::UniqueViolation
        }
    }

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

    #[tokio::test]
    async fn a_refusal_of_the_database_keeps_only_its_code() {
        let refused = async { Err::<(), _>(sqlx::Error::Database(Box::new(Refusal))) };
        let error = in_time(refused).await.unwrap_err();
        assert_eq!(error.to_string(), "server: SQLSTATE 23505");
    }

    #[tokio::test]
    async fn a_broken_connection_keeps_no_text_of_the_library() {
        let broken = async { Err::<(), _>(sqlx::Error::Protocol("text of a library".into())) };
        let error = in_time(broken).await.unwrap_err();
        assert_eq!(error.to_string(), "server: the connection failed");
    }

    #[tokio::test]
    async fn a_missing_row_is_not_a_broken_connection() {
        let missing = async { Err::<(), _>(sqlx::Error::RowNotFound) };
        let error = in_time(missing).await.unwrap_err();
        assert_eq!(
            error.to_string(),
            "server: a row that must exist is missing"
        );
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
