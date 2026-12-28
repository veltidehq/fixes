//! The test of the connection: the App, the repositories that it can reach, and one token for the first of them.

use std::time::Duration;

use serde::Serialize;
use tokio::time::timeout;

use super::Error;
use super::calls::{Api, Installation, PAGE_SIZE};
use super::failure::{Reason, Stopped};
use super::manifest::has_each_right;
use super::settings::UsableApp;
use super::token::{self, Signature, Task, Wanted};

/// The page waits 40 s, and the check of the session and the read of the key can need 4 s before this.
pub const TEST_LIMIT: Duration = Duration::from_secs(30);
/// The most names in one answer.
const NAMES_LIMIT: usize = 1_000;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct GithubTest {
    /// `None` is a pass.
    pub reason: Option<Reason>,
    pub status: Option<u16>,
    pub repositories: Vec<String>,
    pub repository_count: usize,
    pub suspended_accounts: Vec<String>,
}

pub async fn run(app: &UsableApp) -> Result<GithubTest, Error> {
    let api = Api::at(&app.address)?;
    // The key signed one time before Fixes saved it.
    let signature = Signature::of(app.id, &app.private_key).ok_or(Error::NotConnected)?;
    let tested = timeout(TEST_LIMIT, test(&api, &signature)).await;
    let tested = tested.unwrap_or(Err(Stopped::by(Reason::NoAnswerInTime, None)));
    Ok(tested.unwrap_or_else(|stopped| GithubTest {
        reason: Some(stopped.reason),
        status: stopped.status,
        ..GithubTest::default()
    }))
}

async fn test(api: &Api, signature: &Signature) -> Result<GithubTest, Stopped> {
    let app = api.app(signature).await?;
    if !has_each_right(&app.body.permissions) {
        return Err(Stopped::by(Reason::PermissionsMissing, Some(app.status)));
    }
    let mut test = GithubTest::default();
    // The installation and the ID of the first repository.
    let mut first = None;
    for (installation, status) in installations(api, signature).await? {
        if installation.suspended_at.is_some() {
            test.suspended_accounts.push(installation.account.login);
            continue;
        }
        if !has_each_right(&installation.permissions) {
            return Err(Stopped::by(Reason::PermissionsMissing, Some(status)));
        }
        let found = list(api, signature, installation.id, &mut test).await?;
        first = first.or(found.map(|repository| (installation.id, repository)));
    }
    if let Some((installation, repository)) = first {
        let wanted = Wanted::Id(repository);
        token::for_repository(api, signature, installation, wanted, Task::ReadCode).await?;
    }
    Ok(test)
}

/// Each page, with the HTTP status of its answer. The limit of the whole test also ends this loop.
pub async fn installations(
    api: &Api,
    signature: &Signature,
) -> Result<Vec<(Installation, u16)>, Stopped> {
    let mut all = Vec::new();
    for page in 1.. {
        let found = api.installations(signature, page).await?;
        let is_last = found.body.len() < PAGE_SIZE;
        all.extend(found.body.into_iter().map(|one| (one, found.status)));
        if is_last {
            break;
        }
    }
    Ok(all)
}

/// Adds the repositories of one installation to the test. Gives the ID of the first one.
async fn list(
    api: &Api,
    signature: &Signature,
    installation: u64,
    test: &mut GithubTest,
) -> Result<Option<u64>, Stopped> {
    let token = token::to_list(api, signature, installation).await?;
    let mut first = None;
    for page in 1.. {
        let found = api.repositories(&token, page).await?.body;
        // Each page has the count of the whole installation, also when the list is full already.
        if page == 1 {
            test.repository_count += found.total_count;
            first = found.repositories.first().map(|repository| repository.id);
        }
        let is_last = found.repositories.len() < PAGE_SIZE;
        let names = found.repositories.into_iter().map(|one| one.full_name);
        let space = NAMES_LIMIT - test.repositories.len();
        test.repositories.extend(names.take(space));
        if is_last || test.repositories.len() == NAMES_LIMIT {
            break;
        }
    }
    Ok(first)
}
