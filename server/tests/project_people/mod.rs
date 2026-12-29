//! The people of a Project with the real program: their roles, the Approvers, and what a person without a role learns.

mod approver_names;
mod approvers;
mod list;
mod refused;
mod roles;
mod saved_together;
mod search;
mod silent_database;
mod waiting;

use serde_json::{Value, json};

use crate::identity_provider::Person;
use crate::people_access::{add_person, refusal};
use crate::projects::PROJECTS;
use crate::running_fixes::{Answer, Browser};
use crate::{Install, TestResult};

pub(crate) const HEDY: Person = Person {
    subject: "subject-of-hedy",
    email: Some("hedy@example.com"),
    email_verified: Some(true),
    name: Some("Hedy Lamarr"),
};
/// An ID that no Project and no person has.
pub(crate) const NOBODY: &str = "019b7000-0000-7000-8000-000000000099";

pub(crate) const MAINTAINER: &str = r#"{"role": "maintainer"}"#;
pub(crate) const VIEWER: &str = r#"{"role": "viewer"}"#;
pub(crate) const NO_ROLE: &str = r#"{"role": null}"#;
pub(crate) const NAME: &str = r#"{"is_approver": true}"#;
pub(crate) const REMOVE_NAME: &str = r#"{"is_approver": false}"#;

/// A Project without GitHub, because its roles do not need one. Gives its ID.
pub(crate) async fn add_project(install: &Install, name: &str) -> TestResult<String> {
    let id = sqlx::query_scalar(
        "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
         SELECT gen_random_uuid(), $1, 'https://github.com', count(*), 'acme/x' FROM projects.projects
         RETURNING id::text",
    );
    Ok(id.bind(name).fetch_one(&install.fixes.database).await?)
}

/// The person `number` of the configured provider, who has no browser in this test.
async fn person(install: &Install, number: usize) -> TestResult<String> {
    add_person(install, install.provider.issuer(), number, false).await
}

pub(crate) fn project_path(project: &str) -> String {
    format!("{PROJECTS}/{project}")
}

pub(crate) fn people_path(project: &str) -> String {
    format!("{PROJECTS}/{project}/people")
}

/// A change of the role or of the name as Approver. `body` is one of the texts above.
pub(crate) async fn change(
    browser: &mut Browser,
    project: &str,
    person: &str,
    body: &str,
) -> TestResult<Answer> {
    let path = format!("{}/{person}", people_path(project));
    browser.send_json("PATCH", &path, body).await
}

/// A change that must pass. It says nothing, because the page loads the list again.
pub(crate) async fn changed(
    browser: &mut Browser,
    project: &str,
    person: &str,
    body: &str,
) -> TestResult {
    let answer = change(browser, project, person, body).await?;
    assert_eq!((answer.status, &*answer.body), (204, ""), "{body}");
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    Ok(())
}

/// The first page of the people of a Project.
async fn people(browser: &mut Browser, project: &str) -> TestResult<Value> {
    let answer = browser.get(&people_path(project)).await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.json()
}

fn rows_of(page: &Value) -> &[Value] {
    page["people"].as_array().map_or(&[], Vec::as_slice)
}

/// The names of the people who can approve in this Project, in the order of the names. Checks the fields about the whole Project too.
async fn approvers(
    browser: &mut Browser,
    project: &str,
    are_named: bool,
) -> TestResult<Vec<String>> {
    let page = people(browser, project).await?;
    assert_eq!(page["next_cursor"], Value::Null, "one page is all people");
    let can_approve = rows_of(&page)
        .iter()
        .filter(|one| one["is_approver"] == true);
    let names = can_approve.map(|one| one["name"].as_str().unwrap_or_default().to_owned());
    let mut names: Vec<_> = names.collect();
    names.sort_unstable();
    let of_the_project = (&page["are_approvers_named"], &page["approver_count"]);
    let expected = (&json!(are_named), &json!(names.len()));
    assert_eq!(of_the_project, expected, "{page}");
    Ok(names)
}

/// Each row of the roles with its version, which each write changes.
async fn role_rows(install: &Install) -> TestResult<Vec<String>> {
    let rows = "SELECT format('%s %s', one.xmin, row_to_json(one)) FROM access.project_roles AS one ORDER BY 1";
    Ok(sqlx::query_scalar(rows)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// Each entry about a person in a Project, the oldest first: the action, who did it, about whom, and where.
async fn entries(install: &Install) -> TestResult<Vec<String>> {
    let entries = "SELECT format('%s: %s, %s, %s', action, person_name, subject_name, project_name)
         FROM access.audit_entries WHERE subject_kind = 'person' AND project_id IS NOT NULL
         ORDER BY created_at, id";
    Ok(sqlx::query_scalar(entries)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// The entries after the first `earlier` ones, in the order of their texts: the entries of one change have no order.
async fn entries_after(install: &Install, earlier: usize) -> TestResult<Vec<String>> {
    let mut new = entries(install).await?.split_off(earlier);
    new.sort_unstable();
    Ok(new)
}

/// The answer is the one for a Project that does not exist, also in its words.
pub(crate) fn assert_hidden(answer: &Answer, case: &str) {
    assert_eq!(
        refusal(answer),
        (404, "not_found".to_owned()),
        "{case}: {answer:?}"
    );
    let message = &answer.json().unwrap_or_default()["error"]["message"];
    assert_eq!(*message, "This address does not exist.", "{case}");
}
