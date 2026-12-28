//! The list of Projects: 25 on a page, in the order of the names without a difference for capital letters, then of the IDs.

use serde_json::Value;
use url::form_urlencoded::byte_serialize;

use super::{PROJECTS, fields};
use crate::people_access::{end, refusal, signed_in};
use crate::{ADA, Install, TestResult, install};

/// 55 Projects. Many have the same name, some only with other capital letters.
async fn add_rows(install: &Install) -> TestResult<Vec<(String, String)>> {
    let names = ["billing", "Billing", "BILLING", "accounts", "Zebra"];
    let mut rows = Vec::new();
    for number in 0..55_usize {
        // A later row has a smaller ID, so the order is not the one of the inserts.
        let id = format!("019b7000-0000-7000-8000-0000000000{:02}", 90 - number);
        let name = names[number % names.len()];
        sqlx::query(
            "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
             VALUES ($1::uuid, $2, 'https://github.com', $3, 'acme/x')",
        )
        .bind(&id)
        .bind(name)
        .bind(i64::try_from(number)?)
        .execute(&install.fixes.database)
        .await?;
        rows.push((name.to_lowercase(), id));
    }
    rows.sort_unstable();
    Ok(rows)
}

fn projects(page: &Value) -> Vec<(String, String)> {
    let text = |project: &Value, field: &str| project[field].as_str().unwrap_or("").to_owned();
    let projects = page["projects"].as_array().into_iter().flatten();
    projects
        .map(|project| (text(project, "name").to_lowercase(), text(project, "id")))
        .collect()
}

#[tokio::test]
async fn container_the_list_has_pages_of_25_in_the_order_of_the_names() -> TestResult {
    let install = install("project_list", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let empty = ada.get(PROJECTS).await?;
    assert_eq!(empty.body, r#"{"projects":[],"next_cursor":null}"#);
    assert_eq!(empty.header("cache-control"), Some("no-store"));

    let expected = add_rows(&install).await?;
    let mut listed = Vec::new();
    let mut sizes = Vec::new();
    let mut next = PROJECTS.to_owned();
    loop {
        let page = ada.get(&next).await?;
        assert_eq!(page.status, 200, "{page:?}");
        let page = page.json()?;
        assert_eq!(fields(&page), ["next_cursor", "projects"]);
        let projects = projects(&page);
        sizes.push(projects.len());
        listed.extend(projects);
        let Some(cursor) = page["next_cursor"].as_str() else {
            break;
        };
        assert!(sizes.len() < 3, "the third page names one more page");
        let cursor: String = byte_serialize(cursor.as_bytes()).collect();
        next = format!("{PROJECTS}?cursor={cursor}");
        // A new Project before the place of the cursor moves nothing on the next page.
        if sizes.len() == 1 {
            sqlx::query(
                "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
                 VALUES (gen_random_uuid(), 'aaa', 'https://github.com', 1000, 'acme/x')",
            )
            .execute(&install.fixes.database)
            .await?;
        }
    }
    assert_eq!(sizes, [25, 25, 5]);
    assert_eq!(listed, expected);

    for cursor in ["", "x", "AAAA"] {
        let answer = ada.get(&format!("{PROJECTS}?cursor={cursor}")).await?;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(&answer), expected, "{cursor}");
    }
    end(install, &[&ada], &[ADA]).await
}
