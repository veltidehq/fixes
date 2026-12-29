//! Giving, changing and taking a role: what the person can do at the next request, and the entry of each change.

use serde_json::{Value, json};

use super::{MAINTAINER, NAME, NO_ROLE, VIEWER};
use super::{
    add_project, assert_hidden, change, changed, entries, people, project_path, role_rows, rows_of,
};
use crate::people_access::{
    GRACE, PEOPLE_LIST, add_person, change_role, end, refusal, set_admin, signed_in,
};
use crate::projects::PROJECTS;
use crate::running_fixes::Browser;
use crate::{ADA, ME, TestResult, install};

const LIMITS: &str = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;

/// The roles of the person in `browser`, as `GET /people/me` gives them.
async fn own_roles(browser: &mut Browser) -> TestResult<Value> {
    let me = browser.get(ME).await?;
    assert_eq!(me.status, 200, "{me:?}");
    Ok(me.json()?["project_roles"].clone())
}

/// The IDs in the list of Projects of the person in `browser`.
async fn listed(browser: &mut Browser) -> TestResult<Vec<String>> {
    let list = browser.get(PROJECTS).await?;
    assert_eq!(list.status, 200, "{list:?}");
    let list = list.json()?;
    let projects = list["projects"].as_array().ok_or("no list")?.iter();
    let ids = projects.filter_map(|one| one["id"].as_str());
    Ok(ids.map(str::to_owned).collect())
}

#[tokio::test]
async fn container_a_role_applies_to_the_next_request_of_the_person() -> TestResult {
    let install = install("role_next", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let billing = add_project(&install, "Billing").await?;
    let ledger = add_project(&install, "Ledger").await?;
    assert_eq!(own_roles(&mut grace).await?, json!([]));
    assert_eq!(listed(&mut grace).await?, [""; 0]);

    // Each step, and whether Grace can read the Project and save its limits after it.
    for (body, role, can_read, can_save) in [
        (VIEWER, Some("viewer"), true, false),
        (MAINTAINER, Some("maintainer"), true, true),
        (VIEWER, Some("viewer"), true, false),
        (NO_ROLE, None, false, false),
        (MAINTAINER, Some("maintainer"), true, true),
        (NO_ROLE, None, false, false),
    ] {
        changed(&mut ada, &billing, &grace_id, body).await?;
        let expected: Vec<_> = role
            .iter()
            .map(|role| json!({"project_id": billing, "role": role}))
            .collect();
        assert_eq!(own_roles(&mut grace).await?, json!(expected), "{body}");
        let visible: Vec<_> = role.iter().map(|_| billing.clone()).collect();
        assert_eq!(listed(&mut grace).await?, visible, "{body}");

        let read = grace.get(&project_path(&billing)).await?;
        if can_read {
            let of_ada = ada.get(&project_path(&billing)).await?;
            assert_eq!((read.status, &read.body), (200, &of_ada.body), "{body}");
        } else {
            assert_hidden(&read, body);
        }
        let limits = format!("{}/limits", project_path(&billing));
        let saved = grace.send_json("PUT", &limits, LIMITS).await?;
        if can_save {
            assert_eq!(saved.status, 200, "{body}: {saved:?}");
        } else {
            assert_hidden(&saved, body);
        }
        // A role in one Project says nothing about another one.
        assert_hidden(&grace.get(&project_path(&ledger)).await?, body);
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_each_change_of_a_role_has_one_entry_and_the_same_again_has_none() -> TestResult {
    let install = install("role_entries", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let billing = add_project(&install, "Billing").await?;
    let mut expected: Vec<String> = Vec::new();
    for (body, action) in [
        // There is no role to take yet.
        (NO_ROLE, None),
        (VIEWER, Some("viewer_role_given")),
        (VIEWER, None),
        (MAINTAINER, Some("maintainer_role_given")),
        (MAINTAINER, None),
        (VIEWER, Some("viewer_role_given")),
        (NO_ROLE, Some("project_role_taken")),
        (NO_ROLE, None),
    ] {
        let before = role_rows(&install).await?;
        changed(&mut ada, &billing, &grace_id, body).await?;
        expected.extend(action.map(|one| format!("{one}: Ada Lovelace, Grace Hopper, Billing")));
        assert_eq!(entries(&install).await?, expected, "{body}");
        if action.is_none() {
            assert_eq!(role_rows(&install).await?, before, "{body}");
        }
    }

    // The record shows the person as the object, and the Project to which the entry belongs.
    let path = format!("/api/v1/audit-entries?project_id={billing}&action=maintainer_role_given");
    let page = ada.get(&path).await?;
    assert_eq!(page.status, 200, "{page:?}");
    let page = page.json()?;
    let [entry] = page["audit_entries"].as_array().map_or(&[][..], |all| all) else {
        return Err(format!("not one entry: {page}").into());
    };
    let ada_party = json!({"id": ada_id, "name": "Ada Lovelace", "email": "ada@example.com"});
    let grace_subject = json!({"kind": "person", "id": grace_id, "name": "Grace Hopper", "email": "grace@example.com"});
    assert_eq!(entry["person"], ada_party);
    assert_eq!(entry["subject"], grace_subject);
    assert_eq!(entry["project"], json!({"id": billing, "name": "Billing"}));
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_an_admin_needs_no_role_and_keeps_one_after_the_role_admin() -> TestResult {
    let install = install("role_of_admin", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let mut projects = Vec::new();
    for name in ["Zebra", "Billing", "Ledger", "Accounts"] {
        projects.push(add_project(&install, name).await?);
    }
    let hidden_later = projects.pop().ok_or("no Project")?;
    // The order of `project_roles` is the one of the IDs, not of the names, the roles or the changes.
    projects.sort_unstable();
    let roles = ["viewer", "maintainer", "viewer"];
    for (project, role) in projects.iter().zip(roles).rev() {
        assert_eq!(ada.get(&project_path(project)).await?.status, 200);
        assert_eq!(rows_of(&people(&mut ada, project).await?).len(), 0);
        let body = json!({"role": role}).to_string();
        changed(&mut ada, project, &ada_id, &body).await?;
    }
    let roles = projects.iter().zip(roles);
    let roles: Vec<_> = roles
        .map(|(project, role)| json!({"project_id": project, "role": role}))
        .collect();
    let me = json!({
        "id": ada_id, "name": "Ada Lovelace", "email": "ada@example.com", "is_admin": true,
        "project_roles": roles,
    });
    assert_eq!(ada.get(ME).await?.json()?, me);
    assert_eq!(
        listed(&mut ada).await?.len(),
        4,
        "an Admin sees each Project"
    );

    set_admin(&install, &grace_id, true).await?;
    // Fixes itself takes the role Admin, because only this operation could take the other roles too.
    let taken = change_role(&mut grace, &ada_id, false).await?;
    assert_eq!(taken.status, 200, "{taken:?}");
    assert_eq!(own_roles(&mut ada).await?, json!(roles));
    assert_eq!(listed(&mut ada).await?.len(), 3);
    assert_eq!(ada.get(&project_path(&projects[0])).await?.status, 200);
    assert_hidden(&ada.get(&project_path(&hidden_later)).await?, "no role");
    // A Maintainer reads the people, and changes nobody.
    let answer = change(&mut ada, &projects[1], &grace_id, VIEWER).await?;
    assert_hidden(&answer, "a change by a Maintainer");
    assert_eq!(rows_of(&people(&mut ada, &projects[1]).await?).len(), 1);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// After a change of provider, an Admin still sees and takes the roles from before it.
#[tokio::test]
async fn container_a_person_of_an_earlier_provider_counts_as_each_other_person() -> TestResult {
    let install = install("role_earlier", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let earlier = add_person(&install, "https://earlier.example", 1, false).await?;
    changed(&mut ada, &billing, &earlier, MAINTAINER).await?;
    let page = people(&mut ada, &billing).await?;
    let expected = json!({
        "people": [{
            "id": earlier, "name": "Person 1", "email": "person-1@example.com",
            "role": "maintainer", "is_approver": true,
        }],
        "are_approvers_named": false, "approver_count": 1, "next_cursor": null,
    });
    assert_eq!(page, expected);
    changed(&mut ada, &billing, &earlier, NAME).await?;
    changed(&mut ada, &billing, &earlier, NO_ROLE).await?;
    assert_eq!(rows_of(&people(&mut ada, &billing).await?).len(), 0);
    end(install, &[&ada], &[ADA]).await
}

/// A role in a Project gives no right in the install.
#[tokio::test]
async fn container_a_maintainer_is_no_admin() -> TestResult {
    let install = install("role_no_admin", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let billing = add_project(&install, "Billing").await?;
    changed(&mut ada, &billing, &grace_id, MAINTAINER).await?;
    let forbidden = (403, "forbidden".to_owned());
    let new = r#"{"name": "Other", "repository": "acme/other"}"#;
    let search = format!("{PEOPLE_LIST}?search=ada&without_role_in={billing}");
    let answers = [
        grace.send_json("POST", PROJECTS, new).await?,
        grace.get(PEOPLE_LIST).await?,
        grace.get(&search).await?,
        grace.get("/api/v1/audit-entries").await?,
    ];
    for answer in answers {
        assert_eq!(refusal(&answer), forbidden, "{answer:?}");
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
