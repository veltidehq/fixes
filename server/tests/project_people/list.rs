//! The list of the people of a Project: 25 on a page, Maintainers first, then the newest person.

use serde_json::{Map, Value, json};
use url::form_urlencoded::byte_serialize;

use super::{HEDY, MAINTAINER, NAME, NOBODY, REMOVE_NAME, VIEWER};
use super::{add_project, assert_hidden, changed, people, people_path, person, rows_of};
use crate::people_access::{GRACE, end, refusal, signed_in};
use crate::running_fixes::Browser;
use crate::{ADA, TestResult, install};

/// The page after `page`, as Next page opens it.
async fn next_page(browser: &mut Browser, project: &str, page: &Value) -> TestResult<Value> {
    let cursor = page["next_cursor"].as_str().ok_or("no next page")?;
    let cursor: String = byte_serialize(cursor.as_bytes()).collect();
    let path = format!("{}?cursor={cursor}", people_path(project));
    let next = browser.get(&path).await?;
    assert_eq!(next.status, 200, "{next:?}");
    next.json()
}

fn ids(page: &Value) -> Vec<&str> {
    let ids = rows_of(page).iter().filter_map(|one| one["id"].as_str());
    ids.collect()
}

#[tokio::test]
async fn container_the_people_have_pages_of_25_with_the_maintainers_first() -> TestResult {
    let install = install("people_pages", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let other = add_project(&install, "Ledger").await?;
    let (mut maintainers, mut viewers) = (Vec::new(), Vec::new());
    // 27 Maintainers and 3 Viewers, so the first page ends with a Maintainer.
    for number in 0..30_usize {
        let id = person(&install, number).await?;
        let is_viewer = number % 10 == 5;
        let role = if is_viewer { VIEWER } else { MAINTAINER };
        changed(&mut ada, &billing, &id, role).await?;
        let of_role = if is_viewer {
            &mut viewers
        } else {
            &mut maintainers
        };
        of_role.push(id);
    }
    let elsewhere = person(&install, 30).await?;
    changed(&mut ada, &other, &elsewhere, MAINTAINER).await?;
    maintainers.reverse();
    viewers.reverse();
    let expected = [maintainers.clone(), viewers.clone()].concat();

    let first = people(&mut ada, &billing).await?;
    assert_eq!(rows_of(&first).len(), 25);
    // With a page that counts rows, this new person moves each later row.
    let late = person(&install, 31).await?;
    changed(&mut ada, &billing, &late, MAINTAINER).await?;
    let last = next_page(&mut ada, &billing, &first).await?;
    assert_eq!([ids(&first), ids(&last)].concat(), expected);
    assert_eq!(last["next_cursor"], Value::Null);
    for page in [&first, &last] {
        let mut fields: Vec<_> = page.as_object().into_iter().flat_map(Map::keys).collect();
        fields.sort_unstable();
        let all = [
            "approver_count",
            "are_approvers_named",
            "next_cursor",
            "people",
        ];
        assert_eq!(fields, all, "{page}");
    }
    // The person 25 is the newest Viewer, and has no address.
    let of_25 = rows_of(&last).iter().find(|one| one["name"] == "Person 25");
    let expected = json!({
        "id": viewers[0], "name": "Person 25", "email": null, "role": "viewer", "is_approver": false,
    });
    assert_eq!(of_25, Some(&expected));
    end(install, &[&ada], &[ADA]).await
}

/// The next page starts after the last Viewer of this one, and not with the first Viewer again.
#[tokio::test]
async fn container_a_page_can_end_with_a_viewer() -> TestResult {
    let install = install("people_page_viewer", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let mut expected = Vec::new();
    for number in 0..28_usize {
        let id = person(&install, number).await?;
        let role = if number == 27 { MAINTAINER } else { VIEWER };
        changed(&mut ada, &billing, &id, role).await?;
        expected.push(id);
    }
    expected.reverse();
    let first = people(&mut ada, &billing).await?;
    assert_eq!(rows_of(&first)[24]["role"], "viewer");
    let last = next_page(&mut ada, &billing, &first).await?;
    assert_eq!([ids(&first), ids(&last)].concat(), expected);
    assert_eq!(last["next_cursor"], Value::Null);
    end(install, &[&ada], &[ADA]).await
}

/// `are_approvers_named` and `approver_count` are about the whole Project, on each page.
#[tokio::test]
async fn container_the_approvers_are_counted_in_the_whole_project() -> TestResult {
    let install = install("people_count", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let viewer = person(&install, 1).await?;
    changed(&mut ada, &billing, &viewer, VIEWER).await?;
    let mut maintainers = Vec::new();
    for number in 2..29_usize {
        let id = person(&install, number).await?;
        changed(&mut ada, &billing, &id, MAINTAINER).await?;
        maintainers.push(id);
    }
    // The two oldest Maintainers and the Viewer are on the last page.
    let on_the_last_page = [&maintainers[1], &maintainers[0], &viewer];
    let fields = |page: &Value| {
        (
            page["are_approvers_named"].clone(),
            page["approver_count"].clone(),
        )
    };
    let can_approve = |page: &Value| {
        let approvers = rows_of(page)
            .iter()
            .filter(|one| one["is_approver"] == true);
        approvers.count()
    };

    let both = async |ada: &mut Browser| -> TestResult<[Value; 2]> {
        let first = people(ada, &billing).await?;
        let last = next_page(ada, &billing, &first).await?;
        assert_eq!(ids(&last), on_the_last_page.map(String::as_str));
        Ok([first, last])
    };
    let [first, last] = both(&mut ada).await?;
    for page in [&first, &last] {
        assert_eq!(fields(page), (json!(false), json!(27)));
    }
    assert_eq!((can_approve(&first), can_approve(&last)), (25, 2));

    // The only name that is new is on the last page, and the first page says it too.
    changed(&mut ada, &billing, &viewer, NAME).await?;
    let [first, last] = both(&mut ada).await?;
    for page in [&first, &last] {
        assert_eq!(fields(page), (json!(true), json!(28)));
    }
    assert_eq!((can_approve(&first), can_approve(&last)), (25, 3));

    // Now each name is on the first page, and the Maintainers of the last page have none.
    for person in on_the_last_page {
        changed(&mut ada, &billing, person, REMOVE_NAME).await?;
    }
    let [first, last] = both(&mut ada).await?;
    for page in [&first, &last] {
        assert_eq!(fields(page), (json!(true), json!(25)));
    }
    assert_eq!((can_approve(&first), can_approve(&last)), (25, 0));
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_each_person_with_a_role_reads_the_same_list() -> TestResult {
    let install = install("people_readers", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let (mut hedy, hedy_id) = signed_in(&install, HEDY).await?;
    let billing = add_project(&install, "Billing").await?;
    let path = people_path(&billing);
    changed(&mut ada, &billing, &grace_id, MAINTAINER).await?;
    assert_hidden(&hedy.get(&path).await?, "no role");
    changed(&mut ada, &billing, &hedy_id, VIEWER).await?;

    let list = ada.get(&path).await?;
    let expected = json!({
        "people": [
            {"id": grace_id, "name": "Grace Hopper", "email": "grace@example.com",
                "role": "maintainer", "is_approver": true},
            {"id": hedy_id, "name": "Hedy Lamarr", "email": "hedy@example.com",
                "role": "viewer", "is_approver": false},
        ],
        "are_approvers_named": false, "approver_count": 1, "next_cursor": null,
    });
    assert_eq!((list.status, list.json()?), (200, expected));
    assert_eq!(list.header("cache-control"), Some("no-store"));
    for browser in [&mut grace, &mut hedy] {
        let same = browser.get(&path).await?;
        assert_eq!((same.status, &same.body), (200, &list.body));
        let head = browser.send("HEAD", &path, None).await?;
        assert_eq!((head.status, &*head.body), (200, ""));
        for cursor in ["", "x", "AAAA"] {
            let answer = browser.get(&format!("{path}?cursor={cursor}")).await?;
            let expected = (400, "invalid_request".to_owned());
            assert_eq!(refusal(&answer), expected, "{cursor}");
        }
    }
    // An Admin gets no empty list for a Project that does not exist.
    for unknown in [NOBODY, "not-a-uuid"] {
        assert_hidden(&ada.get(&people_path(unknown)).await?, unknown);
    }
    let browsers = [&ada, &grace, &hedy];
    end(install, &browsers, &[ADA, GRACE, HEDY]).await
}
