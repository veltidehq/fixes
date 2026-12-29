//! Nothing shows that a Project exists to a person without a role in it: not its address, and not the list.

use serde_json::Value;
use url::form_urlencoded::byte_serialize;

use super::PROJECTS;
use crate::identity_provider::Person;
use crate::people_access::{GRACE, end, signed_in};
use crate::project_people::{
    HEDY, MAINTAINER, NOBODY, VIEWER, add_project, assert_hidden, changed, people_path,
    project_path,
};
use crate::running_fixes::Browser;
use crate::{ADA, Install, TestResult, install};

const KATE: Person = Person {
    subject: "subject-of-kate",
    email: Some("kate@example.com"),
    email_verified: Some(true),
    name: Some("Kate Johnson"),
};
const LIMITS: &str = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;

#[tokio::test]
async fn container_a_hidden_project_gives_the_same_bytes_as_an_unknown_one() -> TestResult {
    let install = install("project_hidden", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let (mut hedy, hedy_id) = signed_in(&install, HEDY).await?;
    let hidden = add_project(&install, "Billing").await?;
    let own = add_project(&install, "Ledger").await?;
    changed(&mut ada, &own, &grace_id, MAINTAINER).await?;
    changed(&mut ada, &hidden, &hedy_id, MAINTAINER).await?;
    let unknown = grace.get(&project_path(NOBODY)).await?;
    assert_hidden(&unknown, "an ID of nobody");

    // Grace has a role in another Project, and Kate has none at all.
    let (mut kate, _) = signed_in(&install, KATE).await?;
    for project in [&*hidden, NOBODY, "not-a-uuid", "%20"] {
        let path = project_path(project);
        let people = people_path(project);
        let of_hedy = format!("{people}/{hedy_id}");
        let of_nobody = format!("{people}/{NOBODY}");
        for (method, path, body) in [
            ("GET", &path, ""),
            ("GET", &people, ""),
            ("GET", &format!("{people}?cursor=x"), ""),
            ("PUT", &format!("{path}/limits"), LIMITS),
            ("PUT", &format!("{path}/limits"), "{"),
            ("POST", &format!("{path}/tests"), ""),
            // Hedy has a role in the hidden Project, and nobody has the other ID.
            ("PATCH", &of_hedy, VIEWER),
            ("PATCH", &of_nobody, VIEWER),
            ("PATCH", &of_hedy, "{"),
        ] {
            for browser in [&mut grace, &mut kate] {
                let answer = browser.send_json(method, path, body).await?;
                let same = (unknown.status, &unknown.body);
                assert_eq!((answer.status, &answer.body), same, "{method} {path}");
                for name in ["content-type", "cache-control", "content-length"] {
                    let case = format!("{name}: {method} {path}");
                    assert_eq!(answer.header(name), unknown.header(name), "{case}");
                }
                if method == "GET" {
                    let head = browser.send("HEAD", path, None).await?;
                    assert_eq!((head.status, &*head.body), (404, ""), "HEAD {path}");
                }
            }
        }
    }
    // The same requests of a person with the role pass, so the role was the cause.
    assert_eq!(hedy.get(&project_path(&hidden)).await?.status, 200);
    assert_eq!(hedy.get(&people_path(&hidden)).await?.status, 200);
    let browsers = [&ada, &grace, &hedy, &kate];
    end(install, &browsers, &[ADA, GRACE, HEDY, KATE]).await
}

/// Projects whose names change between hidden ones and the ones of Grace. Gives the IDs of hers, in the order of the names.
async fn add_projects(
    install: &Install,
    ada: &mut Browser,
    person: &str,
    visible: usize,
) -> TestResult<Vec<String>> {
    let mut own = Vec::new();
    for number in 0..visible {
        add_project(install, &format!("{number:02} a hidden one")).await?;
        let id = add_project(install, &format!("{number:02} b")).await?;
        changed(ada, &id, person, VIEWER).await?;
        own.push(id);
    }
    add_project(install, "zz the last hidden one").await?;
    Ok(own)
}

async fn page(browser: &mut Browser, cursor: Option<&str>) -> TestResult<Value> {
    let cursor: String = cursor
        .into_iter()
        .flat_map(|cursor| byte_serialize(cursor.as_bytes()))
        .collect();
    let query = if cursor.is_empty() {
        String::new()
    } else {
        format!("?cursor={cursor}")
    };
    let answer = browser.get(&format!("{PROJECTS}{query}")).await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.json()
}

fn ids(page: &Value) -> Vec<&str> {
    let projects = page["projects"].as_array().into_iter().flatten();
    projects.filter_map(|one| one["id"].as_str()).collect()
}

#[tokio::test]
async fn container_a_page_of_the_list_has_only_visible_projects() -> TestResult {
    let install = install("project_visible", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let own = add_projects(&install, &mut ada, &grace_id, 26).await?;

    let first = page(&mut grace, None).await?;
    assert_eq!(ids(&first), own[..25], "the size counts no hidden one");
    let cursor = first["next_cursor"].as_str().ok_or("no cursor")?;
    let second = page(&mut grace, Some(cursor)).await?;
    assert_eq!(ids(&second), own[25..]);
    assert_eq!(second["next_cursor"], Value::Null);

    // A cursor of Ada stands at a hidden Project. For Grace it is only a place in the order of the names.
    let of_ada = page(&mut ada, None).await?;
    let names: Vec<_> = of_ada["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let last = names.last().ok_or("no Project")?;
    assert_eq!(last["name"], "12 a hidden one");
    let cursor = of_ada["next_cursor"].as_str().ok_or("no cursor")?;
    let after = page(&mut grace, Some(cursor)).await?;
    assert_eq!(ids(&after), own[12..]);
    assert_eq!(after["next_cursor"], Value::Null);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// 25 visible Projects are one page, also when hidden ones come after them.
#[tokio::test]
async fn container_a_full_page_names_no_next_page_for_a_hidden_project() -> TestResult {
    let install = install("project_full_page", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let (mut hedy, _) = signed_in(&install, HEDY).await?;
    let own = add_projects(&install, &mut ada, &grace_id, 25).await?;
    let only = page(&mut grace, None).await?;
    assert_eq!(ids(&only), own);
    assert_eq!(only["next_cursor"], Value::Null);
    let empty = hedy.get(PROJECTS).await?;
    let expected = r#"{"projects":[],"next_cursor":null}"#;
    assert_eq!((empty.status, &*empty.body), (200, expected));
    assert!(page(&mut ada, None).await?["next_cursor"].is_string());
    let browsers = [&ada, &grace, &hedy];
    end(install, &browsers, &[ADA, GRACE, HEDY]).await
}
