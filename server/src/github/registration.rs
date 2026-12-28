//! A registration that waits for GitHub: the address, the account and the person who started it.

use aws_lc_rs::rand;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use url::Url;
use uuid::Uuid;

use super::{Error, Fields};
use crate::access::audit::Actor;
use crate::access::audit::limits::{begin, in_time};
use crate::secrets::{has_only_a_path, is_protected};

const ADDRESS_LIMIT: usize = 2_000;
const ORGANISATION_LIMIT: usize = 100;
const STATE_BYTES: usize = 32;

/// What the Admin entered.
#[derive(Debug)]
pub struct Start {
    pub address: String,
    pub organisation: Option<String>,
}

impl Start {
    pub fn read(mut fields: Fields) -> Result<Self, Error> {
        let address = fields.remove("address").ok_or(Error::InvalidRequest)?;
        let address = address.trim();
        let is_readable = !address.is_empty()
            && address.chars().count() <= ADDRESS_LIMIT
            && !address.contains(char::is_control);
        let organisation = fields.remove("organization");
        let organisation = organisation.map(|name| name.trim().to_owned());
        let is_known = organisation
            .as_ref()
            .is_none_or(|name| is_word(name, ORGANISATION_LIMIT));
        if !is_readable || !is_known || !fields.is_empty() {
            return Err(Error::InvalidRequest);
        }
        let address = github_address(address).ok_or(Error::AddressNotPermitted)?;
        Ok(Self {
            address,
            organisation,
        })
    }
}

/// Only signs that mean nothing in an address: letters, digits, `-` and `_`.
pub fn is_word(text: &str, limit: usize) -> bool {
    let is_permitted = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    !text.is_empty() && text.len() <= limit && text.bytes().all(is_permitted)
}

/// The root of a GitHub server. The parts of github.com and ghe.com are other services with other API addresses.
/// NOTE: a page policy knows only letters, digits, `-` and `.` in a host. With another sign, a browser stops the form.
fn github_address(text: &str) -> Option<String> {
    let is_end = |sign: char| sign == '/' || sign.is_whitespace();
    let url = Url::parse(text.trim_end_matches(is_end)).ok()?;
    let host = url.host_str()?;
    let is_other_service = [".github.com", ".ghe.com"]
        .iter()
        .any(|service| host.ends_with(service));
    let is_permitted = is_protected(&url)
        && host.split('.').all(|part| is_word(part, ADDRESS_LIMIT))
        && !host.contains('_')
        && has_only_a_path(&url)
        && url.path() == "/"
        && !is_other_service;
    is_permitted.then(|| url.origin().ascii_serialization())
}

/// The ID, with which the browser opens the form.
#[derive(Serialize)]
pub struct Started {
    pub id: Uuid,
}

#[derive(FromRow)]
pub struct Registration {
    pub id: Uuid,
    pub state: String,
    pub address: String,
    pub organisation: Option<String>,
}

pub async fn start(pool: &PgPool, start: &Start, actor: &Actor) -> Result<Started, Error> {
    let mut state = [0; STATE_BYTES];
    rand::fill(&mut state).map_err(|_| Error::Random)?;
    let id = Uuid::now_v7();
    let saved = async {
        let mut transaction = begin(pool, "BEGIN").await?;
        sqlx::query(
            "DELETE FROM github.registrations WHERE created_at <= now() - interval '1 hour'",
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query(
            "INSERT INTO github.registrations (id, state, address, organisation, person_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(URL_SAFE_NO_PAD.encode(state))
        .bind(&start.address)
        .bind(&start.organisation)
        .bind(actor.id)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await
    };
    in_time(saved).await??;
    Ok(Started { id })
}

impl Registration {
    /// Only for the person who started it, and only for one hour.
    pub async fn with_id(pool: &PgPool, id: Uuid, person: Uuid) -> Result<Option<Self>, Error> {
        find(pool, Some(id), None, person).await
    }

    /// The same as `with_id`, for the return from GitHub.
    pub async fn with_state(
        pool: &PgPool,
        state: &str,
        person: Uuid,
    ) -> Result<Option<Self>, Error> {
        // PostgreSQL refuses some texts, and those are no `state` of Fixes either.
        if !is_word(state, URL_SAFE_NO_PAD.encode([0; STATE_BYTES]).len()) {
            return Ok(None);
        }
        find(pool, None, Some(state), person).await
    }
}

async fn find(
    pool: &PgPool,
    id: Option<Uuid>,
    state: Option<&str>,
    person: Uuid,
) -> Result<Option<Registration>, Error> {
    let found = async {
        let mut transaction = begin(pool, "BEGIN READ ONLY").await?;
        sqlx::query_as(
            "SELECT id, state, address, organisation FROM github.registrations
             WHERE (id = $1 OR state = $2) AND person_id = $3
               AND created_at > now() - interval '1 hour'",
        )
        .bind(id)
        .bind(state)
        .bind(person)
        .fetch_optional(&mut *transaction)
        .await
    };
    Ok(in_time::<_, sqlx::Error>(found).await??)
}
