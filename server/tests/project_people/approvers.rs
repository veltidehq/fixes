//! Who can approve in a Project: its Maintainers, or exactly the named people as soon as one is named.

use serde_json::json;

use super::{MAINTAINER, NAME, NO_ROLE, REMOVE_NAME, VIEWER};
use super::{
    add_project, approvers, change, changed, entries, entries_after, people, person, role_rows,
};
use crate::people_access::{end, refusal, signed_in};
use crate::running_fixes::Browser;
use crate::{ADA, Install, TestResult, install};

/// A Project with the Maintainers 1 and 2 and the Viewers 3 and 4. Gives its ID and the IDs of the four people.
async fn team(
    install: &Install,
    ada: &mut Browser,
    name: &str,
) -> TestResult<(String, [String; 4])> {
    let project = add_project(install, name).await?;
    let team = [
        person(install, 1).await?,
        person(install, 2).await?,
        person(install, 3).await?,
        person(install, 4).await?,
    ];
    for (person, role) in team.iter().zip([MAINTAINER, MAINTAINER, VIEWER, VIEWER]) {
        changed(ada, &project, person, role).await?;
    }
    Ok((project, team))
}

#[tokio::test]
async fn container_without_a_name_the_maintainers_are_the_approvers() -> TestResult {
    let install = install("approvers_default", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let project = add_project(&install, "Billing").await?;
    // Ada is an Admin without a role here, so nobody can approve.
    let empty = json!({
        "people": [], "are_approvers_named": false, "approver_count": 0, "next_cursor": null,
    });
    assert_eq!(people(&mut ada, &project).await?, empty);
    let first = person(&install, 1).await?;
    changed(&mut ada, &project, &first, VIEWER).await?;
    assert_eq!(approvers(&mut ada, &project, false).await?, [""; 0]);
    changed(&mut ada, &project, &first, MAINTAINER).await?;
    assert_eq!(approvers(&mut ada, &project, false).await?, ["Person 1"]);

    let second = person(&install, 2).await?;
    changed(&mut ada, &project, &second, MAINTAINER).await?;
    let both = ["Person 1", "Person 2"];
    assert_eq!(approvers(&mut ada, &project, false).await?, both);
    // Without a name, the right goes away with the role Maintainer.
    changed(&mut ada, &project, &first, VIEWER).await?;
    assert_eq!(approvers(&mut ada, &project, false).await?, ["Person 2"]);
    let entries = entries(&install).await?;
    assert!(
        entries.iter().all(|one| !one.contains("approver")),
        "nobody was named: {entries:?}"
    );
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_the_first_name_also_names_the_maintainers_of_that_moment() -> TestResult {
    let install = install("approvers_first", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (billing, [_, _, third, fourth]) = team(&install, &mut ada, "Billing").await?;
    let other = add_project(&install, "Ledger").await?;
    changed(&mut ada, &other, &fourth, MAINTAINER).await?;
    let earlier = entries(&install).await?.len();

    changed(&mut ada, &billing, &third, NAME).await?;
    let named = ["Person 1", "Person 2", "Person 3"];
    assert_eq!(approvers(&mut ada, &billing, true).await?, named);
    let of_the_first: Vec<_> = named
        .iter()
        .map(|name| format!("approver_named: Ada Lovelace, {name}, Billing"))
        .collect();
    assert_eq!(entries_after(&install, earlier).await?, of_the_first);

    // The same name again writes nothing.
    let before = role_rows(&install).await?;
    changed(&mut ada, &billing, &third, NAME).await?;
    assert_eq!(role_rows(&install).await?, before);
    assert_eq!(entries_after(&install, earlier).await?.len(), 3);

    // A later Maintainer is an Approver only after a name, and not after the name of another person.
    changed(&mut ada, &billing, &fourth, MAINTAINER).await?;
    assert_eq!(approvers(&mut ada, &billing, true).await?, named);
    let fifth = person(&install, 5).await?;
    changed(&mut ada, &billing, &fifth, VIEWER).await?;
    changed(&mut ada, &billing, &fifth, NAME).await?;
    let without_the_fourth = ["Person 1", "Person 2", "Person 3", "Person 5"];
    assert_eq!(
        approvers(&mut ada, &billing, true).await?,
        without_the_fourth
    );
    let earlier = entries(&install).await?.len();
    changed(&mut ada, &billing, &fourth, NAME).await?;
    let all = ["Person 1", "Person 2", "Person 3", "Person 4", "Person 5"];
    assert_eq!(approvers(&mut ada, &billing, true).await?, all);
    let expected = ["approver_named: Ada Lovelace, Person 4, Billing"];
    assert_eq!(entries_after(&install, earlier).await?, expected);

    // The names of one Project do not count in another one.
    assert_eq!(approvers(&mut ada, &other, false).await?, ["Person 4"]);
    end(install, &[&ada], &[ADA]).await
}

/// The name of a Maintainer as the first one also keeps the other Maintainers.
#[tokio::test]
async fn container_a_maintainer_as_the_first_name_takes_the_right_from_nobody() -> TestResult {
    let install = install("approvers_own", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (billing, [first, ..]) = team(&install, &mut ada, "Billing").await?;
    let earlier = entries(&install).await?.len();
    changed(&mut ada, &billing, &first, NAME).await?;
    let both = ["Person 1", "Person 2"];
    assert_eq!(approvers(&mut ada, &billing, true).await?, both);
    let expected = both.map(|name| format!("approver_named: Ada Lovelace, {name}, Billing"));
    assert_eq!(entries_after(&install, earlier).await?, expected);

    // Now the Admin can take the right from one Maintainer, who stays Maintainer.
    changed(&mut ada, &billing, &first, REMOVE_NAME).await?;
    assert_eq!(approvers(&mut ada, &billing, true).await?, ["Person 2"]);
    let page = people(&mut ada, &billing).await?;
    let of_first = super::rows_of(&page).iter().find(|one| one["id"] == *first);
    let of_first = of_first.ok_or("Person 1 is not in the list")?;
    assert_eq!(of_first["role"], "maintainer");
    let earlier = earlier + 2;
    let expected = ["approver_removed: Ada Lovelace, Person 1, Billing"];
    assert_eq!(entries_after(&install, earlier).await?, expected);
    // The person has no name now, so the same again writes nothing.
    changed(&mut ada, &billing, &first, REMOVE_NAME).await?;
    assert_eq!(entries_after(&install, earlier).await?, expected);
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_only_a_person_with_a_role_in_the_project_can_be_named() -> TestResult {
    let install = install("approvers_refused", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (billing, [first, _, third, _]) = team(&install, &mut ada, "Billing").await?;
    let other = add_project(&install, "Ledger").await?;
    let stranger = person(&install, 6).await?;
    changed(&mut ada, &other, &stranger, MAINTAINER).await?;
    changed(&mut ada, &other, &stranger, NAME).await?;
    let (rows, before) = (role_rows(&install).await?, entries(&install).await?);

    // An Admin and a named Maintainer of another Project have no role here. A refusal names no Maintainer either.
    for person in [&ada_id, &stranger] {
        let answer = change(&mut ada, &billing, person, NAME).await?;
        assert_eq!(refusal(&answer), (409, "role_needed".to_owned()));
    }
    // While nobody is named in this Project, this person would still approve after the change.
    let answer = change(&mut ada, &billing, &first, REMOVE_NAME).await?;
    assert_eq!(refusal(&answer), (409, "approver_by_role".to_owned()));
    // Nothing goes away for a Viewer without a name and for a person without a role.
    for person in [&third, &stranger, &ada_id] {
        changed(&mut ada, &billing, person, REMOVE_NAME).await?;
    }
    assert_eq!(role_rows(&install).await?, rows);
    assert_eq!(entries(&install).await?, before);
    assert_eq!(
        approvers(&mut ada, &billing, false).await?,
        ["Person 1", "Person 2"]
    );
    // With a role, the same person can be named.
    changed(&mut ada, &billing, &stranger, VIEWER).await?;
    changed(&mut ada, &billing, &stranger, NAME).await?;
    let answer = change(&mut ada, &billing, &ada_id, NAME).await?;
    assert_eq!(refusal(&answer), (409, "role_needed".to_owned()));
    assert_eq!(
        approvers(&mut ada, &billing, true).await?,
        ["Person 1", "Person 2", "Person 6"]
    );
    // The end of the name, and of the role with its name, is only about this Project.
    for body in [REMOVE_NAME, NAME, NO_ROLE] {
        changed(&mut ada, &billing, &stranger, body).await?;
        let elsewhere = approvers(&mut ada, &other, true).await?;
        assert_eq!(elsewhere, ["Person 6"], "{body}");
    }
    assert_eq!(
        approvers(&mut ada, &billing, true).await?,
        ["Person 1", "Person 2"]
    );
    end(install, &[&ada], &[ADA]).await
}
