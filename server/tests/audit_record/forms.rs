//! PostgreSQL refuses each form of an entry that AD-20 does not have, also when a part of it is NULL.

use sqlx::AssertSqlSafe;

use crate::people_access::end;
use crate::{TestResult, install};

const COLUMNS: [&str; 10] = [
    "person_id",
    "person_name",
    "person_email",
    "run_id",
    "subject_kind",
    "subject_id",
    "subject_name",
    "subject_email",
    "project_id",
    "project_name",
];
const ID: &str = "'019b0000-0000-7000-8000-000000000001'";
const OTHER: &str = "'019b0000-0000-7000-8000-000000000002'";

const PERSON: [(&str, &str); 2] = [("person_id", ID), ("person_name", "'Ada'")];
const EMAIL: [(&str, &str); 1] = [("person_email", "'ada@example.com'")];
const RUN: [(&str, &str); 1] = [("run_id", ID)];
const CHANGED: [(&str, &str); 3] = [
    ("subject_kind", "'person'"),
    ("subject_id", OTHER),
    ("subject_name", "'Grace'"),
];
const CHANGED_EMAIL: [(&str, &str); 1] = [("subject_email", "'grace@example.com'")];
const SUBJECT_IS_PROJECT: [(&str, &str); 3] = [
    ("subject_kind", "'project'"),
    ("subject_id", OTHER),
    ("subject_name", "'Billing'"),
];
const PROJECT: [(&str, &str); 2] = [("project_id", OTHER), ("project_name", "'Billing'")];

type Values<'a> = Vec<(&'a str, &'a str)>;

/// An entry with these values, and NULL in each other column.
fn statement(values: &Values) -> String {
    let cells = COLUMNS.map(|column| {
        let given = values.iter().find(|(name, _)| *name == column);
        given.map_or("NULL", |(_, value)| value)
    });
    format!(
        "INSERT INTO access.audit_entries (id, action, {}) VALUES (gen_random_uuid(), 'x', {})",
        COLUMNS.join(", "),
        cells.join(", ")
    )
}

fn without<'a>(values: &Values<'a>, column: &str) -> Values<'a> {
    let kept = values.iter().filter(|(name, _)| *name != column);
    kept.copied().collect()
}

fn with<'a>(values: &Values<'a>, column: &'a str, value: &'a str) -> Values<'a> {
    let mut values = without(values, column);
    values.push((column, value));
    values
}

#[tokio::test]
async fn container_an_entry_has_one_doer_and_a_whole_object_and_project() -> TestResult {
    let install = install("audit_forms", "ada@example.com").await?;
    let of_person = [&PERSON[..], &EMAIL, &CHANGED, &CHANGED_EMAIL].concat();
    let of_install = PERSON.to_vec();
    let of_project = [&PERSON[..], &SUBJECT_IS_PROJECT, &PROJECT].concat();
    let of_run = [&RUN[..], &PROJECT].concat();
    let run_and_object = [&RUN[..], &CHANGED, &PROJECT].concat();
    let run_and_project = [&RUN[..], &SUBJECT_IS_PROJECT, &PROJECT].concat();
    let good = [
        &of_person,
        &of_install,
        &of_project,
        &of_run,
        &run_and_object,
        &run_and_project,
    ];
    for values in good {
        let added = sqlx::query(AssertSqlSafe(statement(values)));
        let added = added.execute(&install.fixes.database).await;
        assert!(added.is_ok(), "{values:?}: {added:?}");
    }

    let only_project = PROJECT.to_vec();
    let wrong = [
        ("nobody", only_project.clone()),
        ("both", [&PERSON[..], &RUN, &PROJECT].concat()),
        ("a person without an ID", without(&of_install, "person_id")),
        (
            "a person without a name",
            without(&of_install, "person_name"),
        ),
        ("a Run with a name", with(&of_run, "person_name", "'Ada'")),
        (
            "a Run with an email",
            with(&of_run, "person_email", "'x@example.com'"),
        ),
        ("a Run without a Project", RUN.to_vec()),
        (
            "an object without a kind",
            without(&of_person, "subject_kind"),
        ),
        ("an object without an ID", without(&of_person, "subject_id")),
        (
            "an object without a name",
            without(&of_person, "subject_name"),
        ),
        ("only a kind", with(&of_install, "subject_kind", "'person'")),
        (
            "only an email",
            with(&of_install, "subject_email", "'x@example.com'"),
        ),
        (
            "an email of a Project",
            with(&of_project, "subject_email", "'x@example.com'"),
        ),
        (
            "an email of another kind",
            with(&of_person, "subject_kind", "'fix_pr'"),
        ),
        ("a Project without an ID", without(&of_run, "project_id")),
        ("a Project without a name", without(&of_run, "project_name")),
        (
            "an object that is another Project",
            with(&of_project, "project_id", ID),
        ),
        (
            "an object with another name of the Project",
            with(&of_project, "project_name", "'Other'"),
        ),
        (
            "an object that is a Project, without the Project",
            [&PERSON[..], &SUBJECT_IS_PROJECT].concat(),
        ),
    ];
    for (case, values) in wrong {
        let refused = sqlx::query(AssertSqlSafe(statement(&values)));
        let refused = refused.execute(&install.fixes.database).await;
        let code = match &refused {
            Err(sqlx::Error::Database(error)) => error.code().map(String::from),
            _ => None,
        };
        // The code of a CHECK, because a mistake in the statement is not this refusal.
        assert_eq!(code.as_deref(), Some("23514"), "{case}: {refused:?}");
    }
    let number = "SELECT count(*) FROM access.audit_entries";
    assert_eq!(install.fixes.number(number).await?, 6);
    end(install, &[], &[]).await
}
