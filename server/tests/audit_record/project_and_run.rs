//! The entries of Projects and of Runs: the list, the filter by Project and the file. Story 2.9 writes the first entry of a Run.

use serde_json::{Value, json};

use super::list_and_file::{address, entries_of};
use super::{ENTRIES, EXPORT};
use crate::people_access::{end, signed_in};
use crate::{ADA, Install, TestResult, install};

const BILLING: &str = "019b7000-0000-7000-8000-000000000001";
const LEDGER: &str = "019b7000-0000-7000-8000-000000000002";
const RUN: &str = "019b8000-0000-7000-8000-000000000001";

/// Three entries of 2020: a Project with an earlier name, a Run in it, and another Project.
async fn add_entries(install: &Install) -> TestResult {
    let added = sqlx::query(
        "INSERT INTO access.audit_entries (id, created_at, action, person_id, person_name, run_id,
             subject_kind, subject_id, subject_name, project_id, project_name)
         VALUES
         ('019b0000-0000-7000-9000-000000000001', '2020-03-01T12:00:00Z', 'project_added',
             '019b0000-0000-7000-8000-000000000001', 'Hedy', NULL,
             'project', $1::uuid, 'Old name', $1::uuid, 'Old name'),
         ('019b0000-0000-7000-9000-000000000002', '2020-03-02T12:00:00Z', 'project_limits_changed',
             NULL, NULL, $3::uuid, NULL, NULL, NULL, $1::uuid, 'billing'),
         ('019b0000-0000-7000-9000-000000000003', '2020-03-03T12:00:00Z', 'project_added',
             '019b0000-0000-7000-8000-000000000001', 'Hedy', NULL,
             'project', $2::uuid, 'Accounts', $2::uuid, 'Accounts')",
    );
    let added = added.bind(BILLING).bind(LEDGER).bind(RUN);
    let added = added.execute(&install.fixes.database).await?;
    assert_eq!(added.rows_affected(), 3);
    Ok(())
}

fn last_part_of_each_id(page: &Value) -> Vec<&str> {
    let ids = entries_of(page).iter().filter_map(|one| one["id"].as_str());
    ids.filter_map(|id| id.strip_prefix("019b0000-0000-7000-9000-00000000000"))
        .collect()
}

#[tokio::test]
async fn container_the_list_and_the_file_know_a_project_and_a_run() -> TestResult {
    let install = install("audit_project", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    add_entries(&install).await?;

    let page = ada.get(ENTRIES).await?.json()?;
    let entries = entries_of(&page);
    assert_eq!(entries.len(), 4, "{page}");
    let of_run = json!({
        "id": "019b0000-0000-7000-9000-000000000002",
        "created_at": "2020-03-02T12:00:00.000000Z",
        "action": "project_limits_changed",
        "person": null,
        "run": {"id": RUN},
        "subject": null,
        "project": {"id": BILLING, "name": "billing"},
    });
    assert_eq!(entries[2], of_run);
    let of_project = json!({
        "id": "019b0000-0000-7000-9000-000000000001",
        "created_at": "2020-03-01T12:00:00.000000Z",
        "action": "project_added",
        "person": {"id": "019b0000-0000-7000-8000-000000000001", "name": "Hedy", "email": null},
        "run": null,
        "subject": {"kind": "project", "id": BILLING, "name": "Old name", "email": null},
        "project": {"id": BILLING, "name": "Old name"},
    });
    assert_eq!(entries[3], of_project);
    // Each Project one time, with the name of its newest entry. A Run is nobody in the list of the people.
    let projects = json!([
        {"id": LEDGER, "name": "Accounts"},
        {"id": BILLING, "name": "billing"},
    ]);
    assert_eq!(page["projects"], projects);
    let people: Vec<_> = page["people"].as_array().into_iter().flatten().collect();
    let people: Vec<_> = people.iter().map(|one| &one["name"]).collect();
    assert_eq!(people, ["Ada Lovelace", "Hedy"]);

    for (filter, expected) in [
        (vec![("project_id", BILLING)], vec!["2", "1"]),
        (vec![("project_id", LEDGER)], vec!["3"]),
        // A person is no Project.
        (vec![("project_id", &*ada_id)], vec![]),
        (
            vec![("project_id", BILLING), ("action", "project_added")],
            vec!["1"],
        ),
        (
            vec![("project_id", BILLING), ("from", "2020-03-02T00:00:00Z")],
            vec!["2"],
        ),
    ] {
        let page = ada.get(&address(ENTRIES, &filter)).await?.json()?;
        assert_eq!(last_part_of_each_id(&page), expected, "{filter:?}");
        assert_eq!(page["projects"], projects, "they do not depend on it");
        let file = ada.get(&address(EXPORT, &filter)).await?;
        assert_eq!(file.status, 200, "{file:?}");
        let rows = file.body.lines().count() - 1;
        assert_eq!(rows, expected.len(), "{filter:?}");
    }

    let file = ada
        .get(&address(EXPORT, &[("project_id", BILLING)]))
        .await?;
    let mut rows = file.body.lines().skip(1);
    let empty = "\"\",".repeat(6);
    let of_run = format!(
        "\"019b0000-0000-7000-9000-000000000002\",\"2020-03-02T12:00:00.000000Z\",\"project_limits_changed\",{empty}\"{RUN}\",\"\",\"{BILLING}\",\"billing\""
    );
    assert_eq!(rows.next(), Some(&*of_run));
    let of_project =
        format!("\"{BILLING}\",\"Old name\",\"\",\"\",\"project\",\"{BILLING}\",\"Old name\"");
    let last = rows.next().ok_or("no second row")?;
    assert!(last.ends_with(&of_project), "{last}");
    end(install, &[&ada], &[ADA]).await
}

/// The second page has the filter of the first one too.
#[tokio::test]
async fn container_the_filter_by_project_holds_on_each_page() -> TestResult {
    let install = install("audit_project_pages", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    add_entries(&install).await?;
    // 30 changes of the one Project and 30 of the other, in turn.
    sqlx::query(
        "INSERT INTO access.audit_entries (id, created_at, action, run_id, project_id, project_name)
         SELECT gen_random_uuid(), timestamptz '2021-01-01T00:00:00Z' + number * interval '1 day',
             'project_limits_changed', $3::uuid,
             CASE WHEN number % 2 = 0 THEN $1::uuid ELSE $2::uuid END, 'x'
         FROM generate_series(1, 60) AS number",
    )
    .bind(BILLING)
    .bind(LEDGER)
    .bind(RUN)
    .execute(&install.fixes.database)
    .await?;
    let first = address(ENTRIES, &[("project_id", BILLING)]);
    let first = ada.get(&first).await?.json()?;
    let cursor = first["next_cursor"].as_str().ok_or("no cursor")?;
    let second = address(ENTRIES, &[("project_id", BILLING), ("cursor", cursor)]);
    let second = ada.get(&second).await?.json()?;
    let (first, second) = (entries_of(&first), entries_of(&second));
    assert_eq!((first.len(), second.len()), (25, 7));
    let mut all = first.iter().chain(second);
    assert!(all.all(|entry| entry["project"]["id"] == BILLING));
    end(install, &[&ada], &[ADA]).await
}
