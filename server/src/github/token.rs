//! The signature of the App, and the tokens that it gets. A token for work covers one repository and one task.

use octocrab::auth::{EncodingKey, create_jwt};
use octocrab::models::AppId;
use serde_json::json;

use super::calls::{Api, NewToken, Repository};
use super::failure::{Reason, Stopped};
use super::manifest::Rights;
use super::repository::RepositoryName;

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

/// The one repository of a token: by the ID of GitHub, or by its name for a repository that Fixes does not know yet.
#[derive(Clone, Copy)]
pub enum Wanted<'a> {
    Id(u64),
    Name(&'a RepositoryName),
}

impl Wanted<'_> {
    fn is(self, given: &Repository) -> bool {
        match self {
            Self::Id(id) => given.id == id,
            Self::Name(name) => name.is_same(&given.full_name),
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
/// It gives the repository and no token back, because no work needs one yet.
pub async fn for_repository(
    api: &Api,
    signature: &Signature,
    installation: u64,
    wanted: Wanted<'_>,
    task: Task,
) -> Result<Repository, Stopped> {
    let rights = Rights::from_iter(
        task.rights()
            .iter()
            .map(|(name, right)| ((*name).to_owned(), (*right).to_owned())),
    );
    let limits = match wanted {
        Wanted::Id(id) => json!({"repository_ids": [id], "permissions": rights}),
        // GitHub takes the name without the owner, which is the account of the installation.
        Wanted::Name(name) => json!({"repositories": [name.name()], "permissions": rights}),
    };
    let answer = api.new_token(signature, installation, limits).await?;
    let too_wide = Stopped::by(Reason::TokenTooWide, Some(answer.status));
    covers_only(answer.body, wanted, task).ok_or(too_wide)
}

/// The repository of a token that covers nothing else.
fn covers_only(token: NewToken, wanted: Wanted<'_>, task: Task) -> Option<Repository> {
    let is_selected = token.repository_selection.as_deref() == Some("selected");
    let mut repositories = token.repositories.unwrap_or_default().into_iter();
    let only = repositories.next().filter(|one| wanted.is(one))?;
    let is_narrow =
        is_selected && repositories.next().is_none() && has_only(&token.permissions, task.rights());
    is_narrow.then_some(only)
}

fn has_only(given: &Rights, permitted: &[(&str, &str)]) -> bool {
    given.iter().all(|(name, right)| {
        let right = (name.as_str(), right.as_str());
        right == ALWAYS || permitted.contains(&right)
    })
}
