//! The lookup of one repository, by its name or by the ID that GitHub gave it.

use tokio::time::timeout;

use super::calls::{Api, Repository};
use super::connection_test::{TEST_LIMIT, installations};
use super::failure::{Reason, Stopped};
use super::manifest::has_each_right;
use super::settings::{UsableApp, usable_app};
use super::token::{self, Signature, Task, Wanted};
use super::{Error, Github};

/// The status with which GitHub refuses a token for a repository that the installation does not have.
const VALIDATION_FAILED: u16 = 422;
/// The most signs of an owner or of a name.
const PART_LIMIT: usize = 100;

/// `owner/name`, with only signs that mean nothing in an address.
#[derive(Clone, Debug, PartialEq)]
pub struct RepositoryName {
    full: String,
    /// Where the `/` is.
    slash: usize,
}

impl RepositoryName {
    pub fn read(text: &str) -> Option<Self> {
        let (owner, name) = text.split_once('/')?;
        let is_part = |part: &str| {
            let is_permitted =
                |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_');
            // In an address, `.` and `..` are other folders.
            !["", ".", ".."].contains(&part)
                && part.len() <= PART_LIMIT
                && part.bytes().all(is_permitted)
        };
        (is_part(owner) && is_part(name)).then(|| Self {
            full: text.to_owned(),
            slash: owner.len(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.full
    }

    fn owner(&self) -> &str {
        &self.full[..self.slash]
    }

    pub fn name(&self) -> &str {
        &self.full[self.slash + 1..]
    }

    /// For GitHub, a small letter and its capital are the same.
    pub fn is_same(&self, full_name: &str) -> bool {
        self.full.eq_ignore_ascii_case(full_name)
    }
}

/// What a caller knows about the repository.
pub enum Lookup<'a> {
    Name(&'a RepositoryName),
    Known(&'a Known),
}

/// How Fixes finds a repository again, also after a new name or a move.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    /// Of the GitHub server, because another one can have the same ID for another repository.
    pub address: String,
    pub id: i64,
}

/// The repository with the name that it has now, or the reason of GitHub.
pub type Found = Result<(Known, RepositoryName), Stopped>;

impl Github {
    /// Finds a repository that the App reaches now.
    pub async fn find_repository(&self, lookup: Lookup<'_>) -> Result<Found, Error> {
        look_up(usable_app(self).await?, lookup).await
    }
}

pub async fn look_up(app: UsableApp, lookup: Lookup<'_>) -> Result<Found, Error> {
    let wanted = match lookup {
        Lookup::Name(name) => Wanted::Name(name),
        Lookup::Known(known) if known.address == app.address => {
            Wanted::Id(known.id.cast_unsigned())
        }
        Lookup::Known(_) => return Ok(Err(Stopped::by(Reason::RepositoryNotReached, None))),
    };
    let api = Api::at(&app.address)?;
    // The key signed one time before Fixes saved it.
    let signature = Signature::of(app.id, &app.private_key).ok_or(Error::NotConnected)?;
    let found = timeout(TEST_LIMIT, find(&api, &signature, wanted)).await;
    let found = found.unwrap_or(Err(Stopped::by(Reason::NoAnswerInTime, None)));
    let address = app.address;
    Ok(found.map(|(id, name)| (Known { address, id }, name)))
}

/// Asks each installation that can have the repository for a token, until one has it.
async fn find(
    api: &Api,
    signature: &Signature,
    wanted: Wanted<'_>,
) -> Result<(i64, RepositoryName), Stopped> {
    let (mut without_rights, mut suspended, mut not_reached) = (None, None, None);
    let mut refused = None;
    for (installation, status) in installations(api, signature).await? {
        let owner = &installation.account.login;
        if matches!(wanted, Wanted::Name(name) if !name.owner().eq_ignore_ascii_case(owner)) {
            continue;
        }
        // First, because a suspended account can also lack a new right, and that is not its problem.
        if installation.suspended_at.is_some() {
            suspended = Some(Stopped::by(Reason::AppSuspended, None));
        } else if !has_each_right(&installation.permissions) {
            without_rights = Some(Stopped::by(Reason::PermissionsMissing, Some(status)));
        } else {
            let id = installation.id;
            match token::for_repository(api, signature, id, wanted, Task::ReadCode).await {
                Ok(repository) => return readable(&repository),
                Err(stopped) if stopped.status == Some(VALIDATION_FAILED) => {
                    let reason = Reason::RepositoryNotReached;
                    not_reached = Some(Stopped::by(reason, stopped.status));
                }
                // This account can be another one than the owner of the repository, so the next one can still have it.
                Err(stopped) if is_of_one_account(stopped.reason) => refused = Some(stopped),
                Err(stopped) => return Err(stopped),
            }
        }
    }
    // `refused` comes first: only there, Fixes does not know if the account has the repository.
    let first = refused.or(without_rights).or(suspended).or(not_reached);
    Err(first.unwrap_or(Stopped::by(Reason::RepositoryNotReached, None)))
}

/// Says whether a failure is about one installation, and not about the App or the whole GitHub.
fn is_of_one_account(reason: Reason) -> bool {
    matches!(
        reason,
        Reason::RequestRefused | Reason::NotFound | Reason::TokenTooWide
    )
}

/// The page shows the name and makes an address of it, so it must have the form of a name.
fn readable(repository: &Repository) -> Result<(i64, RepositoryName), Stopped> {
    let id = i64::try_from(repository.id).ok();
    let name = RepositoryName::read(&repository.full_name);
    id.zip(name)
        .ok_or(Stopped::by(Reason::AnswerNotReadable, None))
}
