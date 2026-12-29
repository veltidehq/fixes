//! The return from GitHub: the exchange of the code, and the save of the App with its two credentials.

use serde::Serialize;
use url::Url;

use super::calls::{Api, App, NewApp};
use super::failure::{Reason, Stopped};
use super::manifest::has_each_right;
use super::registration::{Registration, is_word};
use super::settings::{Connection, read_in};
use super::token::Signature;
use super::{Error, Fields, Github};
use crate::access::actor::{Actor, is_still_admin};
use crate::access::audit::limits::{begin, in_time};
use crate::access::audit::{self, Action, Subject};
use crate::secrets::{Credential, has_only_a_path};

const CODE_LIMIT: usize = 200;

/// With it, anybody can get the private key. It becomes a part of an address, so it has only the signs of a word.
/// NOTE: without `Debug`, because it is a credential.
pub struct Code(String);

impl Code {
    pub fn read(text: String) -> Option<Self> {
        is_word(&text, CODE_LIMIT).then_some(Self(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What GitHub put into the address of the return.
pub struct Return {
    code: Code,
    state: String,
}

impl Return {
    pub fn read(mut fields: Fields) -> Result<Self, Error> {
        let code = fields.remove("code").and_then(Code::read);
        let state = fields.remove("state").filter(|state| !state.is_empty());
        match code.zip(state) {
            Some((code, state)) if fields.is_empty() => Ok(Self { code, state }),
            _ => Err(Error::InvalidRequest),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AppResult {
    /// The new connection. `None` with a reason, also when an earlier App stays connected.
    pub connection: Option<Connection>,
    /// `None` is a pass.
    pub reason: Option<Reason>,
    pub status: Option<u16>,
}

impl From<Stopped> for AppResult {
    fn from(stopped: Stopped) -> Self {
        Self {
            connection: None,
            reason: Some(stopped.reason),
            status: stopped.status,
        }
    }
}

/// Runs to its end also without the browser. The address comes from the saved registration, never from the request.
pub async fn finish(github: &Github, returned: &Return, actor: &Actor) -> Result<AppResult, Error> {
    let registration = || Registration::with_state(&github.pool, &returned.state, actor.id);
    let own_turn = github.returns.read().await;
    let open = registration().await?.ok_or(Error::RegistrationUnknown)?;
    let api = Api::at(&open.address)?;
    let stopped = match exchange(&api, &open.address, &returned.code).await {
        Ok(new) => match save(github, &open, &new, actor).await {
            Ok(connection) => {
                return Ok(AppResult {
                    connection: Some(connection),
                    reason: None,
                    status: None,
                });
            }
            Err(error @ (Error::Forbidden | Error::RegistrationUnknown)) => return Err(error),
            Err(error) => {
                tracing::warn!(cause = %error, "a new GitHub App is not saved");
                Stopped::by(Reason::NotSaved, None)
            }
        },
        Err(stopped) => stopped,
    };
    drop(own_turn);
    // GitHub gives a code one time. So another return with it can be the cause, and its save is perhaps on its way.
    // ponytail: this waits for each return of this process, also of other registrations. Only Admins can start one.
    github.finish_returns().await;
    // Without an answer of the database, the first cause is still the one that helps.
    match registration().await {
        Ok(None) => Err(Error::RegistrationUnknown),
        _ => Ok(stopped.into()),
    }
}

/// The App of the code, when Fixes can use it.
async fn exchange(api: &Api, address: &str, code: &Code) -> Result<NewApp, Stopped> {
    let answer = api.exchange(code).await?;
    match problem(&answer.body, address) {
        Some(reason) => Err(Stopped::by(reason, Some(answer.status))),
        None => Ok(answer.body),
    }
}

pub fn problem(new: &NewApp, address: &str) -> Option<Reason> {
    let App {
        id,
        name,
        html_url,
        owner,
        permissions,
    } = &new.app;
    let is_at_github = Url::parse(html_url)
        .is_ok_and(|page| page.origin().ascii_serialization() == address && has_only_a_path(&page));
    let is_whole = [name, &owner.login, &new.webhook_secret]
        .iter()
        .all(|text| !text.trim().is_empty());
    // One signature proves that the key is usable.
    let has_id = i64::try_from(*id).is_ok();
    if !has_id || !is_at_github || !is_whole || Signature::of(*id, &new.pem).is_none() {
        return Some(Reason::AnswerNotReadable);
    }
    (!has_each_right(permissions)).then_some(Reason::PermissionsMissing)
}

/// The App, both credentials, the end of the registration and three entries, or nothing.
async fn save(
    github: &Github,
    registration: &Registration,
    new: &NewApp,
    actor: &Actor,
) -> Result<Connection, Error> {
    let NewApp {
        app,
        pem,
        webhook_secret,
    } = new;
    let address = &registration.address;
    in_time(async {
        let mut transaction = begin(&github.pool, "BEGIN").await?;
        // First, so that a second return waits here and then finds nothing.
        let ended = sqlx::query("DELETE FROM github.registrations WHERE id = $1")
            .bind(registration.id)
            .execute(&mut *transaction)
            .await?;
        if ended.rows_affected() == 0 {
            return Err(Error::RegistrationUnknown);
        }
        if !is_still_admin(&mut transaction, actor.id).await? {
            return Err(Error::Forbidden);
        }
        sqlx::query(
            "INSERT INTO github.app
                 (app_id, address, name, url, owner, connected_by_id, connected_by_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (is_only) DO UPDATE
             SET app_id = excluded.app_id, address = excluded.address, name = excluded.name,
                 url = excluded.url, owner = excluded.owner, connected_at = clock_timestamp(),
                 connected_by_id = excluded.connected_by_id,
                 connected_by_name = excluded.connected_by_name",
        )
        .bind(app.id.cast_signed())
        .bind(address)
        .bind(&app.name)
        .bind(&app.html_url)
        .bind(&app.owner.login)
        .bind(actor.id)
        .bind(&actor.name)
        .execute(&mut *transaction)
        .await?;
        audit::record(
            &mut transaction,
            Action::GithubAppConnected,
            actor.id,
            Subject::Install,
        )
        .await?;
        for (credential, value) in [
            (Credential::GithubPrivateKey, pem),
            (Credential::GithubWebhookSecret, webhook_secret),
        ] {
            let secrets = &github.secrets;
            secrets
                .save(&mut transaction, credential, address, value, actor)
                .await?;
        }
        let connection = read_in(github, &mut transaction).await?;
        let connection = connection.ok_or(sqlx::Error::RowNotFound)?;
        transaction.commit().await?;
        Ok(connection)
    })
    .await?
}
