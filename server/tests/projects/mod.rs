//! The Projects with the real program, PostgreSQL and a stand-in GitHub.

mod add;
mod by_role;
mod connection_test;
mod hidden;
mod limits;
mod list;
mod role_gone;
mod silent_database;

use serde_json::{Map, Value, json};

use crate::github_connection::github::{GitHub, INSTALLATIONS, TOKEN};
use crate::github_connection::{connect, until};
use crate::people_access::signed_in;
use crate::running_fixes::{Answer, Browser};
use crate::{ADA, Install, TestResult, install};

pub(crate) const PROJECTS: &str = "/api/v1/projects";
const PROJECT_ROWS: &str = "SELECT count(*) FROM projects.projects";
const ENTRIES: &str = "SELECT count(*) FROM access.audit_entries WHERE action LIKE 'project%'";

/// Add Project in the form.
async fn add(browser: &mut Browser, name: &str, repository: &str) -> TestResult<Answer> {
    let body = json!({"name": name, "repository": repository}).to_string();
    browser.send_json("POST", PROJECTS, &body).await
}

/// Adds a Project, which must pass. Gives it as the answer has it.
pub(crate) async fn added(
    browser: &mut Browser,
    name: &str,
    repository: &str,
) -> TestResult<Value> {
    let answer = add(browser, name, repository).await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    let body = answer.json()?;
    let expected = json!({"project": body["project"], "reason": null, "status": null});
    assert_eq!(body, expected);
    assert!(body["project"].is_object(), "{body}");
    Ok(body["project"].clone())
}

fn id(project: &Value) -> &str {
    project["id"].as_str().unwrap_or_default()
}

pub(crate) fn path(project: &Value) -> String {
    format!("{PROJECTS}/{}", id(project))
}

/// The address of an operation of this Project.
pub(crate) fn address(project: &Value, last: &str) -> String {
    format!("{}/{last}", path(project))
}

/// The connection test of the Overview.
async fn test(browser: &mut Browser, project: &Value) -> TestResult<Answer> {
    let own = browser.address().to_owned();
    let address = address(project, "tests");
    browser.send("POST", &address, Some(&own)).await
}

/// The Project after a test that Fixes did, also when the test failed.
async fn tested(browser: &mut Browser, project: &Value) -> TestResult<Value> {
    let answer = test(browser, project).await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.json()
}

/// Save for the limits in the Overview.
async fn save_limits(browser: &mut Browser, project: &Value, limits: &str) -> TestResult<Answer> {
    let address = address(project, "limits");
    browser.send_json("PUT", &address, limits).await
}

async fn read(browser: &mut Browser, project: &Value) -> TestResult<Value> {
    let answer = browser.get(&path(project)).await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.json()
}

fn fields(value: &Value) -> Vec<&str> {
    let fields = value.as_object().into_iter().flat_map(Map::keys);
    let mut fields: Vec<_> = fields.map(String::as_str).collect();
    fields.sort_unstable();
    fields
}

/// Fixes with an App that reaches `acme/billing` and `acme/ledger`, and the browser of Ada. Gives the ID of the first one.
async fn connected(test: &str) -> TestResult<(Install, Browser, GitHub, u64)> {
    let install = install(test, "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let names = ["acme/billing", "acme/ledger"].map(str::to_owned);
    let billing = github.install("acme", false, &names);
    connect(&mut ada, &github).await?;
    Ok((install, ada, github, billing))
}

/// Waits until this many requests wait for a lock, also for the one of a row.
pub(crate) async fn until_locked(install: &Install, requests: i64) -> TestResult {
    let waiting = "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'";
    let is_so = async || Ok(install.fixes.number(waiting).await? >= requests);
    until("the requests that wait", is_so).await
}

/// The bodies of the questions for a token.
fn tokens(github: &GitHub) -> Vec<Value> {
    let received = github.received_for(TOKEN).into_iter();
    received.map(|one| one.body).collect()
}

/// Two adds and tests use only these two calls of the closed list.
fn assert_only_lookups(github: &GitHub, since: usize) {
    for request in &github.received()[since..] {
        let is_known = [INSTALLATIONS, TOKEN].contains(&&*request.operation);
        assert!(is_known, "{}", request.operation);
    }
}
