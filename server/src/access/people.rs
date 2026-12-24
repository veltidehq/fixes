//! People and their sessions in PostgreSQL.

use std::time::Duration;

use aws_lc_rs::{digest, rand};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use tokio::time::timeout;
use uuid::Uuid;

use super::Error;
use super::provider::Identity;

// Shorter than the 5 s that the web interface waits for an answer.
const ANSWER_LIMIT: Duration = Duration::from_secs(3);

/// A person as the API shows it.
#[derive(Clone, Debug, FromRow, Serialize)]
pub struct Person {
    id: Uuid,
    name: String,
    email: Option<String>,
    is_admin: bool,
}

/// The session of a request.
#[derive(Clone)]
pub struct Session {
    pub person: Person,
    token_hash: Vec<u8>,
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
    identity.is_email_verified && identity.email.as_ref().is_some_and(is_same)
}

async fn save(
    pool: &PgPool,
    identity: &Identity,
    is_named: bool,
    token_hash: Vec<u8>,
) -> Result<(), sqlx::Error> {
    let mut transaction = pool.begin().await?;
    if is_named {
        // Two people who match at the same time must not both become Admin.
        sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *transaction)
            .await?;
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
        sqlx::query(
            "UPDATE access.people SET is_admin = true
             WHERE id = $1 AND NOT EXISTS (SELECT FROM access.people WHERE is_admin)",
        )
        .bind(person)
        .execute(&mut *transaction)
        .await?;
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

/// Keeps the SQLSTATE and not the text of an error, because that text can have data of a person.
async fn in_time<T>(answer: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, Error> {
    match timeout(ANSWER_LIMIT, answer).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(sqlx::Error::Database(error))) => {
            let state = error.code().unwrap_or_default();
            Err(Error::Database(format!("SQLSTATE {state}")))
        }
        Ok(Err(_)) => Err(Error::Database("the connection failed".to_owned())),
        Err(_) => Err(Error::Database("no answer in time".to_owned())),
    }
}
