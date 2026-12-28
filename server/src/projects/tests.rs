//! Tests of the Projects without a database: what Fixes reads, and what it shows.

use serde_json::{Value, json};
use uuid::Uuid;

use super::project::ProjectConnection;
use super::*;
use crate::github::{Reason, Stopped};

/// Each reason in the order of the contract.
const REASONS: [Reason; 14] = [
    Reason::NoAnswerInTime,
    Reason::CertificateOrTls,
    Reason::NoConnection,
    Reason::Redirect,
    Reason::KeyRefused,
    Reason::NotFound,
    Reason::TooManyRequests,
    Reason::RequestRefused,
    Reason::GithubFailed,
    Reason::AnswerNotReadable,
    Reason::PermissionsMissing,
    Reason::TokenTooWide,
    Reason::AppSuspended,
    Reason::RepositoryNotReached,
];

fn new_project(body: &Value) -> Option<(String, String)> {
    let new = NewProject::read(serde_json::from_value(body.clone()).ok()?)?;
    Some((new.name, new.repository.as_str().to_owned()))
}

#[test]
fn a_new_project_has_a_name_and_a_repository_without_the_spaces_around_them() {
    let read = |name: &str, repository: &str| {
        new_project(&json!({"name": name, "repository": repository}))
    };
    let of = |name: &str, repository: &str| Some((name.to_owned(), repository.to_owned()));
    assert_eq!(
        read(" Billing \t", "\n acme/billing "),
        of("Billing", "acme/billing")
    );
    assert_eq!(
        read("Zoë's 🚲", "A.c-m_e/x.Y-z_0"),
        of("Zoë's 🚲", "A.c-m_e/x.Y-z_0")
    );
    // 100 signs, each of two bytes.
    let longest = "ë".repeat(100);
    assert_eq!(read(&longest, "a/b"), of(&longest, "a/b"));
    let longest = format!("{}/{}", "a".repeat(100), "b".repeat(100));
    assert_eq!(read("x", &longest), of("x", &longest));

    for name in ["", "  ", "a\nb", "a\0b", &"ë".repeat(101)] {
        assert_eq!(read(name, "acme/billing"), None, "{name:?}");
    }
    for repository in [
        "",
        "/",
        "billing",
        "acme/",
        "/billing",
        "acme/billing/x",
        "acme billing",
        "acme/bil ling",
        "acme/bílling",
        "acme/a?b",
        "acme/a%2Fb",
        "acme/..",
        "./billing",
        "https://github.com/acme/billing",
        &format!("acme/{}", "b".repeat(101)),
    ] {
        assert_eq!(read("Billing", repository), None, "{repository:?}");
    }
    for body in [
        json!(["Billing", "acme/billing"]),
        json!({"name": "Billing"}),
        json!({"repository": "acme/billing"}),
        json!({"name": 1, "repository": "acme/billing"}),
        json!({"name": null, "repository": "acme/billing"}),
        json!({"name": "Billing", "repository": "acme/billing", "limits": "none"}),
    ] {
        assert_eq!(new_project(&body), None, "{body}");
    }
}

#[test]
fn both_limits_are_whole_numbers_in_their_range() {
    let read = |body: &str| {
        let limits = ProjectLimits::read(serde_json::from_str(body).ok()?)?;
        Some((limits.runs_at_one_time, limits.run_time_seconds))
    };
    let of = |runs: &str, time: &str| {
        read(&format!(
            r#"{{"runs_at_one_time": {runs}, "run_time_seconds": {time}}}"#
        ))
    };
    assert_eq!(of("1", "60"), Some((1, 60)));
    assert_eq!(of("100", "86400"), Some((100, 86_400)));
    for (runs, time) in [
        ("0", "60"),
        ("101", "60"),
        ("-1", "60"),
        ("1", "0"),
        ("1", "59"),
        ("1", "61"),
        ("1", "90"),
        ("1", "86460"),
        ("1.5", "60"),
        ("1.0", "60"),
        ("1", "60.5"),
        ("\"1\"", "60"),
        ("null", "60"),
        ("1", "null"),
        ("4294967297", "60"),
    ] {
        assert_eq!(of(runs, time), None, "{runs} {time}");
    }
    for body in [
        "{}",
        "[1, 60]",
        r#"{"runs_at_one_time": 1}"#,
        r#"{"run_time_seconds": 60}"#,
        r#"{"runs_at_one_time": 1, "run_time_seconds": 60, "more": 1}"#,
    ] {
        assert_eq!(read(body), None, "{body}");
    }
}

/// The text of an error of PostgreSQL can have the name of a Project, so only a fixed text or a code goes to the log.
#[test]
fn a_database_error_keeps_its_text_for_itself() {
    let error = Error::from(sqlx::Error::Protocol("the name of a Project".to_owned()));
    assert_eq!(error.to_string(), "database: the connection failed");
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
pub fn answer_examples() -> Vec<(&'static str, Value)> {
    let status = |reason| (reason == Reason::NotFound).then_some(404);
    let project = |reason: Option<Reason>| Project {
        id: Uuid::now_v7(),
        name: "Billing".to_owned(),
        repository: "acme/billing".to_owned(),
        repository_url: "https://github.com/acme/billing".to_owned(),
        connection: ProjectConnection {
            tested_at: "2026-12-24T09:12:00.000000Z".to_owned(),
            reason,
            status: reason.and_then(status).map(i32::from),
        },
        limits: reason.is_none().then_some(ProjectLimits {
            runs_at_one_time: 3,
            run_time_seconds: 1_800,
        }),
    };
    let mut examples = Vec::new();
    for reason in REASONS.map(Some).into_iter().chain([None]) {
        let project = project(reason);
        examples.push(("ProjectConnection", json!(project.connection)));
        examples.push(("Project", json!(project)));
    }
    for reason in REASONS {
        let refused = ProjectResult::from(Stopped::by(reason, status(reason)));
        examples.push(("ProjectResult", json!(refused)));
    }
    examples.push(("ProjectResult", json!(ProjectResult::from(project(None)))));
    for next_cursor in [None, Some("a-cursor".to_owned())] {
        let page = ProjectPage {
            projects: vec![project(None)],
            next_cursor,
        };
        examples.push(("ProjectPage", json!(page)));
    }
    examples
}
