//! When the name of an Approver goes away: with the role, with the role Maintainer, and with the last name of the Project.

use super::{MAINTAINER, NAME, NO_ROLE, REMOVE_NAME, VIEWER};
use super::{add_project, approvers, changed, entries, entries_after, person};
use crate::people_access::{end, signed_in};
use crate::{ADA, TestResult, install};

/// Each change of the role of a named person, with its entries and whether the person can still approve.
#[tokio::test]
async fn container_the_name_goes_away_with_the_role_that_gave_it() -> TestResult {
    let install = install("approvers_role", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (one, keeps) = (person(&install, 1).await?, person(&install, 2).await?);
    for (project, role, change, actions, can_approve) in [
        (
            "One",
            VIEWER,
            NO_ROLE,
            &["approver_removed", "project_role_taken"][..],
            false,
        ),
        (
            "Two",
            MAINTAINER,
            NO_ROLE,
            &["approver_removed", "project_role_taken"],
            false,
        ),
        (
            "Three",
            MAINTAINER,
            VIEWER,
            &["approver_removed", "viewer_role_given"],
            false,
        ),
        ("Four", VIEWER, MAINTAINER, &["maintainer_role_given"], true),
    ] {
        let id = add_project(&install, project).await?;
        changed(&mut ada, &id, &one, role).await?;
        // This Viewer keeps a name in each case, so the Maintainers never approve by their role.
        changed(&mut ada, &id, &keeps, VIEWER).await?;
        changed(&mut ada, &id, &keeps, NAME).await?;
        changed(&mut ada, &id, &one, NAME).await?;
        let both = ["Person 1", "Person 2"];
        assert_eq!(approvers(&mut ada, &id, true).await?, both, "{project}");

        let earlier = entries(&install).await?.len();
        changed(&mut ada, &id, &one, change).await?;
        let expected: Vec<_> = actions
            .iter()
            .map(|action| format!("{action}: Ada Lovelace, Person 1, {project}"))
            .collect();
        assert_eq!(entries_after(&install, earlier).await?, expected);
        let after = if can_approve { &both[..] } else { &both[1..] };
        assert_eq!(approvers(&mut ada, &id, true).await?, after, "{project}");

        // The name does not come back with a role, and the Admin can give it to a Viewer again.
        changed(&mut ada, &id, &one, VIEWER).await?;
        assert_eq!(approvers(&mut ada, &id, true).await?, both[1..]);
        changed(&mut ada, &id, &one, NAME).await?;
        assert_eq!(approvers(&mut ada, &id, true).await?, both, "{project}");
    }
    end(install, &[&ada], &[ADA]).await
}

/// Each way in which the last name can go away. Then a Maintainer without a name approves again, also a removed one.
#[tokio::test]
async fn container_after_the_last_name_the_maintainers_approve_again() -> TestResult {
    let install = install("approvers_last", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (removed, last) = (person(&install, 1).await?, person(&install, 2).await?);
    let third = person(&install, 3).await?;
    for (project, change, after) in [
        ("One", REMOVE_NAME, &["Person 1", "Person 2"][..]),
        ("Two", NO_ROLE, &["Person 1"]),
        ("Three", VIEWER, &["Person 1"]),
    ] {
        let id = add_project(&install, project).await?;
        for one in [&removed, &last] {
            changed(&mut ada, &id, one, MAINTAINER).await?;
        }
        // The first name is for both, and then the Admin takes the right from Person 1.
        changed(&mut ada, &id, &last, NAME).await?;
        changed(&mut ada, &id, &removed, REMOVE_NAME).await?;
        assert_eq!(approvers(&mut ada, &id, true).await?, ["Person 2"]);

        changed(&mut ada, &id, &last, change).await?;
        assert_eq!(approvers(&mut ada, &id, false).await?, after, "{project}");
        // The next name is a first one again, so it names the Maintainers of this moment.
        changed(&mut ada, &id, &third, VIEWER).await?;
        changed(&mut ada, &id, &third, NAME).await?;
        let named = [after, &["Person 3"]].concat();
        assert_eq!(approvers(&mut ada, &id, true).await?, named, "{project}");
    }
    end(install, &[&ada], &[ADA]).await
}

/// The last name can also be the one of a Viewer in a Project without a Maintainer: then nobody can approve.
#[tokio::test]
async fn container_without_a_name_and_a_maintainer_nobody_can_approve() -> TestResult {
    let install = install("approvers_nobody", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let project = add_project(&install, "Billing").await?;
    let viewer = person(&install, 1).await?;
    changed(&mut ada, &project, &viewer, VIEWER).await?;
    changed(&mut ada, &project, &viewer, NAME).await?;
    assert_eq!(approvers(&mut ada, &project, true).await?, ["Person 1"]);
    changed(&mut ada, &project, &viewer, REMOVE_NAME).await?;
    assert_eq!(approvers(&mut ada, &project, false).await?, [""; 0]);
    end(install, &[&ada], &[ADA]).await
}
