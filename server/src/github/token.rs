//! The signature of the App, and the tokens that it gets. A token for work covers one repository and one task.

use octocrab::auth::{EncodingKey, create_jwt};
use octocrab::models::AppId;
use serde_json::json;

use super::calls::{Api, NewToken};
use super::failure::{Reason, Stopped};
use super::manifest::Rights;

/// Proves for some minutes that a request is from the App. NOTE: without `Debug`, because it is a credential.
pub struct Signature(String);

impl Signature {
    /// `None` when the text is no RSA key that can sign.
    pub fn of(app: u64, private_key: &str) -> Option<Self> {
        let key = EncodingKey::from_rsa_pem(private_key.as_bytes()).ok()?;
        create_jwt(AppId(app), &key).ok().map(Self)
    }

    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

/// Can only list the repositories of one installation. It never leaves this module.
pub struct ListToken(String);

impl ListToken {
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

/// What Fixes does with a token for one repository. Each task has a fixed list of rights.
#[derive(Clone, Copy)]
pub enum Task {
    ReadCode,
}

impl Task {
    fn rights(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::ReadCode => &[("contents", "read")],
        }
    }
}

/// GitHub adds this right to each token. It gives the names of the repositories.
const ALWAYS: (&str, &str) = ("metadata", "read");

pub async fn to_list(
    api: &Api,
    signature: &Signature,
    installation: u64,
) -> Result<ListToken, Stopped> {
    let limits = json!({"permissions": {"metadata": "read"}});
    let answer = api.new_token(signature, installation, limits).await?;
    if !has_only(&answer.body.permissions, &[]) {
        return Err(Stopped::by(Reason::TokenTooWide, Some(answer.status)));
    }
    Ok(ListToken(answer.body.token))
}

/// Asks for a token for one repository and one task, and refuses a wider one.
/// It gives no token back, because no work needs one yet.
pub async fn for_repository(
    api: &Api,
    signature: &Signature,
    installation: u64,
    repository: u64,
    task: Task,
) -> Result<(), Stopped> {
    let rights = Rights::from_iter(
        task.rights()
            .iter()
            .map(|(name, right)| ((*name).to_owned(), (*right).to_owned())),
    );
    let limits = json!({"repository_ids": [repository], "permissions": rights});
    let answer = api.new_token(signature, installation, limits).await?;
    if !covers_only(&answer.body, repository, task) {
        return Err(Stopped::by(Reason::TokenTooWide, Some(answer.status)));
    }
    Ok(())
}

fn covers_only(token: &NewToken, repository: u64, task: Task) -> bool {
    let repositories = token.repositories.iter().flatten().map(|one| one.id);
    token.repository_selection.as_deref() == Some("selected")
        && repositories.eq([repository])
        && has_only(&token.permissions, task.rights())
}

fn has_only(given: &Rights, permitted: &[(&str, &str)]) -> bool {
    given.iter().all(|(name, right)| {
        let right = (name.as_str(), right.as_str());
        right == ALWAYS || permitted.contains(&right)
    })
}
