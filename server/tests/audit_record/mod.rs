//! The audit record with the real program: each role change has one entry, with the persons of that moment.

mod export;
mod forms;
mod list_and_file;
mod project_and_run;
pub(crate) mod protected;
mod refused_filter;
pub(crate) mod saved_together;

use std::collections::BTreeSet;

use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::github_connection::github::GitHub;
use crate::github_connection::returned;
use crate::identity_provider::Person;
use crate::model_settings::{KEY, MODEL, SETTINGS, TESTS, change};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{
    GRACE, PEOPLE_LIST, add_person, admins, change_role, contract, end, refusal, signed_in,
};
use crate::project_people::{MAINTAINER, NAME, NO_ROLE, REMOVE_NAME, VIEWER};
use crate::{ADA, CURRENT_SESSION, Install, TestResult, install, projects};

pub(crate) const ENTRIES: &str = "/api/v1/audit-entries";
pub(crate) const EXPORT: &str = "/api/v1/audit-entries/export";

/// Ada after a change of her name and address at the identity provider.
pub(crate) const ADA_KING: Person = Person {
    subject: "subject-of-ada",
    email: Some("ada.king@example.com"),
    email_verified: Some(true),
    name: Some("Ada King"),
};

/// A person as an entry keeps it: the ID, and the name and address of that moment.
type Party<'a> = (&'a str, &'a str, Option<&'a str>);

/// An entry of a person as the database has it, without its ID and its time.
#[derive(Debug, PartialEq, FromRow)]
struct Entry {
    action: String,
    person_id: String,
    person_name: String,
    person_email: Option<String>,
    subject_kind: Option<String>,
    subject_id: Option<String>,
    subject_name: Option<String>,
    subject_email: Option<String>,
    project_id: Option<String>,
    project_name: Option<String>,
}

/// An entry about a person, which belongs to no Project.
fn entry(action: &str, by: Party, of: Party) -> Entry {
    Entry {
        action: action.to_owned(),
        person_id: by.0.to_owned(),
        person_name: by.1.to_owned(),
        person_email: by.2.map(str::to_owned),
        subject_kind: Some("person".to_owned()),
        subject_id: Some(of.0.to_owned()),
        subject_name: Some(of.1.to_owned()),
        subject_email: of.2.map(str::to_owned),
        project_id: None,
        project_name: None,
    }
}

/// Each entry, the oldest first.
async fn entries(install: &Install) -> TestResult<Vec<Entry>> {
    let all = "SELECT action, person_id::text AS person_id, person_name, person_email,
                subject_kind, subject_id::text AS subject_id, subject_name, subject_email,
                project_id::text AS project_id, project_name
         FROM access.audit_entries ORDER BY created_at, id";
    Ok(sqlx::query_as(all)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// The time of PostgreSQL, as a text that PostgreSQL reads again.
pub(crate) async fn database_time(install: &Install) -> TestResult<String> {
    Ok(sqlx::query_scalar("SELECT clock_timestamp()::text")
        .fetch_one(&install.fixes.database)
        .await?)
}

/// Role given, role taken and the first Admin have one entry each. No change, no entry.
#[tokio::test]
async fn container_each_role_change_has_one_entry() -> TestResult {
    let install = install("audit_changes", "ada@example.com").await?;
    let start = database_time(&install).await?;
    // A sign-in that gives no role writes nothing.
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    assert_eq!(entries(&install).await?, []);

    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let ada_party = (&*ada_id, "Ada Lovelace", Some("ada@example.com"));
    let grace_party = (&*grace_id, "Grace Hopper", Some("grace@example.com"));
    // For the first Admin, both persons are the person who signed in.
    let mut expected = vec![entry("first_admin_named", ada_party, ada_party)];
    assert_eq!(entries(&install).await?, expected);
    let (ada_again, _) = signed_in(&install, ADA).await?;
    assert_eq!(
        entries(&install).await?,
        expected,
        "a later sign-in of the Admin writes nothing"
    );

    // The person 5 has no address.
    let quiet_id = add_person(&install, install.provider.issuer(), 5, false).await?;
    let quiet = (&*quiet_id, "Person 5", None);
    for (person, is_admin, action, of) in [
        (&grace_id, true, "role_given", grace_party),
        (&quiet_id, true, "role_given", quiet),
        (&quiet_id, false, "role_taken", quiet),
    ] {
        let changed = change_role(&mut ada, person, is_admin).await?;
        assert_eq!(changed.status, 200, "{changed:?}");
        expected.push(entry(action, ada_party, of));
        assert_eq!(entries(&install).await?, expected);
    }

    // No change, no entry: the value that is already there, nobody, and input that Fixes cannot read.
    let nobody = Uuid::now_v7().to_string();
    for (person, is_admin, status) in [
        (&grace_id, true, 200),
        (&quiet_id, false, 200),
        (&ada_id, true, 200),
        (&nobody, true, 404),
    ] {
        let answer = change_role(&mut ada, person, is_admin).await?;
        assert_eq!(answer.status, status, "{answer:?}");
    }
    let path = format!("{PEOPLE_LIST}/{grace_id}");
    let wrong = ada.send_json("PATCH", &path, r#"{"is_admin": 0}"#).await?;
    assert_eq!(refusal(&wrong), (400, "invalid_request".to_owned()));
    assert_eq!(entries(&install).await?, expected);

    let taken = change_role(&mut grace, &ada_id, false).await?;
    assert_eq!(taken.status, 200, "{taken:?}");
    expected.push(entry("role_taken", grace_party, ada_party));
    assert_eq!(entries(&install).await?, expected);
    // A refused change writes nothing: Ada has no role now, and Grace is the last Admin.
    let refused = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(refusal(&refused), (403, "forbidden".to_owned()));
    let refused = change_role(&mut grace, &grace_id, false).await?;
    assert_eq!(refusal(&refused), (409, "last_admin".to_owned()));
    assert_eq!(entries(&install).await?, expected);

    // A sign-in with another name changes the person, and no entry from before it.
    let (ada_later, same_id) = signed_in(&install, ADA_KING).await?;
    assert_eq!(same_id, ada_id);
    assert_eq!(entries(&install).await?, expected);
    let given = change_role(&mut grace, &ada_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    let ada_now = (&*ada_id, "Ada King", Some("ada.king@example.com"));
    expected.push(entry("role_given", grace_party, ada_now));
    assert_eq!(entries(&install).await?, expected);

    // `entries` has the order of the times, so each time is also after the change before it.
    let outside = sqlx::query_scalar(
        "SELECT count(*) FROM access.audit_entries
         WHERE created_at NOT BETWEEN $1::timestamptz AND clock_timestamp()",
    );
    let outside: i64 = outside
        .bind(&start)
        .fetch_one(&install.fixes.database)
        .await?;
    assert_eq!(
        outside, 0,
        "an entry has the time of PostgreSQL at its change"
    );
    let ids = "SELECT count(DISTINCT id) FROM access.audit_entries";
    assert_eq!(install.fixes.number(ids).await?, 6);
    let browsers = [&ada, &grace, &ada_again, &ada_later];
    end(install, &browsers, &[ADA, GRACE, ADA_KING]).await
}

/// Two changes at the same time: one entry for each change that is done, with the time after its wait.
#[tokio::test]
async fn container_two_changes_at_the_same_time_have_one_entry_for_each_that_is_done() -> TestResult
{
    let install = install("audit_race", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    assert_eq!(entries(&install).await?.len(), 2);

    // Nobody gets the lock of the people before both changes wait for it.
    let mut barrier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE access.people IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let open_barrier = async {
        until_waiting(&install, |requests| requests >= 2).await?;
        let opened = database_time(&install).await?;
        barrier.commit().await?;
        TestResult::Ok(opened)
    };
    // Each removes the other, so only the first change is done.
    let by_ada = change_role(&mut ada, &grace_id, false);
    let by_grace = change_role(&mut grace, &ada_id, false);
    let (by_ada, by_grace, opened) = tokio::try_join!(by_ada, by_grace, open_barrier)?;
    let mut statuses = [by_ada.status, by_grace.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 403]);

    let still_admin = admins(&install).await?;
    let [winner] = &still_admin[..] else {
        return Err(format!("not one Admin: {still_admin:?}").into());
    };
    let loser = if *winner == ada_id {
        &grace_id
    } else {
        &ada_id
    };
    let after = entries(&install).await?;
    let new = after[2..].iter();
    let new: Vec<_> = new
        .map(|entry| (&*entry.action, &entry.person_id, entry.subject_id.as_ref()))
        .collect();
    assert_eq!(new, [("role_taken", winner, Some(loser))]);
    // With the time of the start of the transaction, the entry would be older than the wait.
    let late = "SELECT count(*) FROM access.audit_entries WHERE created_at > $1::timestamptz";
    let late: i64 = sqlx::query_scalar(late)
        .bind(&opened)
        .fetch_one(&install.fixes.database)
        .await?;
    assert_eq!(
        late, 1,
        "the time of an entry is after the wait for the lock"
    );
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

const GIVE: Option<(&str, &str)> = Some(("application/json", r#"{"is_admin": true}"#));
const TAKE: Option<(&str, &str)> = Some(("application/json", r#"{"is_admin": false}"#));

const NEW_PROJECT: &str = r#"{"name": "X", "repository": "REPOSITORY"}"#;
const LIMITS: Option<(&str, &str)> = Some((
    "application/json",
    r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#,
));

/// Each operation that changes something writes exactly the entries that the contract declares for it.
#[tokio::test]
async fn container_each_action_of_the_contract_writes_its_entry() -> TestResult {
    let operations = contract::read(contract::FILE)?;
    let install = install("audit_contract", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let own = install.fixes.url.clone();
    let of_grace = format!("{PEOPLE_LIST}/{grace_id}");
    // Nothing listens at the address, so a test of the model ends at once.
    let model = change("http://127.0.0.1:1/v1", MODEL, Some(KEY));
    let model = Some(("application/json", model.as_str()));
    // GitHub already sent the browser of Ada back, so the return connects an App, which the test after it can use.
    let github = GitHub::start().await?;
    github.install(
        "acme",
        false,
        &["acme/billing".to_owned(), "acme/x".to_owned()],
    );
    let registration = json!({"address": github.address()}).to_string();
    let registration = Some(("application/json", registration.as_str()));
    let returned = returned(&mut ada, &github).await?;
    let returned = json!({"code": returned.code, "state": returned.state}).to_string();
    let returned = Some(("application/json", returned.as_str()));

    let new_project = NEW_PROJECT.replace("REPOSITORY", "acme/x");
    let new_project = Some(("application/json", new_project.as_str()));
    // The operations of one Project come after the App in the contract, so this one gets its ID there.
    let mut of_project = [String::new(), String::new(), String::new()];
    let person_in_project = format!("people/{grace_id}");

    let mut checked = 0;
    for operation in operations.iter().filter(|one| one.method != "GET") {
        let method = &*operation.method;
        if operation.path.contains("{project_id}") && of_project[0].is_empty() {
            let project = projects::added(&mut ada, "Billing", "acme/billing").await?;
            of_project = ["limits", "tests", &person_in_project]
                .map(|last| projects::address(&project, last));
        }
        // Each direction of the operation, and whether Grace asks. A new operation needs its calls here.
        let calls = match (method, &*operation.path) {
            ("PATCH", "/api/v1/people/{person_id}") => {
                vec![(false, &*of_grace, GIVE), (false, &*of_grace, TAKE)]
            }
            ("PUT", "/api/v1/model-settings") => vec![(false, SETTINGS, model)],
            ("POST", "/api/v1/model-tests") => vec![(false, TESTS, model)],
            ("DELETE", "/api/v1/sessions/current") => vec![(true, CURRENT_SESSION, None)],
            ("POST", "/api/v1/github-registrations") => {
                vec![(false, "/api/v1/github-registrations", registration)]
            }
            ("POST", "/api/v1/github-apps") => vec![(false, "/api/v1/github-apps", returned)],
            ("POST", "/api/v1/github-tests") => vec![(false, "/api/v1/github-tests", None)],
            ("POST", "/api/v1/projects") => vec![(false, projects::PROJECTS, new_project)],
            ("PUT", "/api/v1/projects/{project_id}/limits") => {
                vec![(false, &*of_project[0], LIMITS)]
            }
            ("POST", "/api/v1/projects/{project_id}/tests") => {
                vec![(false, &*of_project[1], None)]
            }
            // The name comes to a Maintainer, and goes away while the role stays.
            ("PATCH", "/api/v1/projects/{project_id}/people/{person_id}") => {
                [VIEWER, MAINTAINER, NAME, REMOVE_NAME, NO_ROLE]
                    .map(|body| (false, &*of_project[2], Some(("application/json", body))))
                    .to_vec()
            }
            other => return Err(format!("this test has no calls for {other:?}").into()),
        };
        let before = entries(&install).await?.len();
        for (is_by_grace, path, content) in calls {
            let browser = if is_by_grace { &mut grace } else { &mut ada };
            let answer = browser.send_body(method, path, Some(&own), content).await?;
            let is_done = (200..300).contains(&answer.status);
            assert!(is_done, "{method} {path}: {answer:?}");
        }
        let after = entries(&install).await?;
        let written: BTreeSet<_> = after[before..].iter().map(|one| &*one.action).collect();
        let declared: BTreeSet<_> = operation.audit.iter().map(String::as_str).collect();
        assert_eq!(written, declared, "{method} {}", operation.path);
        checked += 1;
    }
    assert!(
        checked >= 11,
        "the contract has the role changes, the sign-out, the model, GitHub and the Projects"
    );

    // With the sign-in of the first Admin, no action of the contract is without an entry.
    let all = entries(&install).await?;
    let written: BTreeSet<_> = all.into_iter().map(|one| one.action).collect();
    let known: BTreeSet<_> = contract::audit_actions(contract::FILE)?
        .into_iter()
        .collect();
    assert_eq!(written, known);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
