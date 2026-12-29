//! Changes that wait: the role of the Admin goes away in the meantime, or another change comes at the same time.

use serde_json::json;

use super::{MAINTAINER, NAME, NO_ROLE, NOBODY, REMOVE_NAME, VIEWER};
use super::{
    add_project, approvers, assert_hidden, change, changed, entries, entries_after, people, person,
    role_rows, rows_of,
};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, change_role, end, set_admin, signed_in};
use crate::projects::until_locked;
use crate::running_fixes::Answer;
use crate::{ADA, Install, TestResult, install};

/// Each change of the people waits for this lock, and no read does.
const LOCK: &str = "LOCK TABLE access.project_roles IN SHARE ROW EXCLUSIVE MODE";

#[tokio::test]
async fn container_an_admin_who_loses_the_role_in_the_wait_learns_and_saves_nothing() -> TestResult
{
    let install = install("people_admin_gone", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let known = person(&install, 1).await?;
    changed(&mut ada, &billing, &known, MAINTAINER).await?;
    let (rows, before) = (role_rows(&install).await?, entries(&install).await?);
    for (project, of, body) in [
        (&*billing, &*known, VIEWER),
        (&*billing, &*known, NO_ROLE),
        (&*billing, &*known, NAME),
        // These would have an answer of their own while Ada is an Admin: 409, 409, no change, and nobody.
        (&*billing, &*known, REMOVE_NAME),
        (&*billing, &*ada_id, NAME),
        (&*billing, &*known, MAINTAINER),
        (&*billing, NOBODY, VIEWER),
        (&*billing, "not-a-uuid", VIEWER),
    ] {
        let mut other = install.fixes.database.begin().await?;
        sqlx::query(LOCK).execute(&mut *other).await?;
        let take_the_role = async {
            until_waiting(&install, |requests| requests >= 1).await?;
            let taken = "UPDATE access.people SET is_admin = false WHERE id = $1::uuid";
            let taken = sqlx::query(taken).bind(&ada_id).execute(&mut *other);
            assert_eq!(taken.await?.rows_affected(), 1);
            Ok(other.commit().await?)
        };
        let late = change(&mut ada, project, of, body);
        let (late, ()) = tokio::try_join!(late, take_the_role)?;
        assert_hidden(&late, &format!("{of} {body}"));
        set_admin(&install, &ada_id, true).await?;
    }
    assert_eq!(role_rows(&install).await?, rows);
    assert_eq!(entries(&install).await?, before);
    end(install, &[&ada], &[ADA]).await
}

/// A change that checked the role Admin keeps it until its commit, so the end of the role waits for the change.
#[tokio::test]
async fn container_the_end_of_the_role_admin_waits_for_a_change_that_checked_it() -> TestResult {
    let install = install("people_admin_first", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let billing = add_project(&install, "Billing").await?;
    let known = person(&install, 1).await?;
    changed(&mut ada, &billing, &known, VIEWER).await?;
    // The change stops at this row, which is after its check of the role.
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("SELECT role FROM access.project_roles FOR UPDATE")
        .execute(&mut *other)
        .await?;
    let take_the_role = async {
        until_locked(&install, 1).await?;
        change_role(&mut grace, &ada_id, false).await
    };
    let go_on = async {
        until_locked(&install, 2).await?;
        Ok(other.commit().await?)
    };
    let by_ada = change(&mut ada, &billing, &known, MAINTAINER);
    let (saved, taken, ()) = tokio::try_join!(by_ada, take_the_role, go_on)?;
    assert_eq!((saved.status, taken.status), (204, 200), "{saved:?}");
    let newest =
        "SELECT action FROM access.audit_entries ORDER BY created_at DESC, id DESC LIMIT 2";
    let newest: Vec<String> = sqlx::query_scalar(newest)
        .fetch_all(&install.fixes.database)
        .await?;
    assert_eq!(newest, ["role_taken", "maintainer_role_given"]);
    let late = change(&mut ada, &billing, &known, VIEWER).await?;
    assert_hidden(&late, "after the end of the role");
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// A change between the two questions of the list: the page has the state before it, in the number and in the rows.
#[tokio::test]
async fn container_the_number_of_approvers_agrees_with_the_people() -> TestResult {
    let install = install("people_snapshot", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let known = person(&install, 1).await?;
    changed(&mut ada, &billing, &known, MAINTAINER).await?;
    // The first lock stops the list after the question for the session, and the second one before its rows.
    let mut before_the_list = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE projects.projects IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *before_the_list)
        .await?;
    let change_in_between = async {
        until_waiting(&install, |requests| requests == 1).await?;
        let mut before_the_rows = install.fixes.database.begin().await?;
        sqlx::query("LOCK TABLE access.people IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *before_the_rows)
            .await?;
        before_the_list.commit().await?;
        until_waiting(&install, |requests| requests == 1).await?;
        let changed = sqlx::query("UPDATE access.project_roles SET role = 'viewer'")
            .execute(&mut *before_the_rows);
        assert_eq!(changed.await?.rows_affected(), 1);
        Ok(before_the_rows.commit().await?)
    };
    let (page, ()) = tokio::try_join!(people(&mut ada, &billing), change_in_between)?;
    let row = &rows_of(&page)[0];
    let seen = (&page["approver_count"], &row["is_approver"], &row["role"]);
    assert_eq!(seen, (&json!(1), &json!(true), &json!("maintainer")));
    // The next question has the new state.
    assert_eq!(approvers(&mut ada, &billing, false).await?, [""; 0]);
    end(install, &[&ada], &[ADA]).await
}

/// Runs both changes so that they overlap: nobody gets the lock before both wait.
async fn at_the_same_time(
    install: &Install,
    one: impl Future<Output = TestResult<Answer>>,
    other: impl Future<Output = TestResult<Answer>>,
) -> TestResult<[Answer; 2]> {
    let mut barrier = install.fixes.database.begin().await?;
    sqlx::query(LOCK).execute(&mut *barrier).await?;
    let open_barrier = async {
        until_waiting(install, |requests| requests >= 2).await?;
        Ok(barrier.commit().await?)
    };
    let (one, other, ()) = tokio::try_join!(one, other, open_barrier)?;
    Ok([one, other])
}

/// Only one of two names is the first one, so each Maintainer gets one name and one entry.
#[tokio::test]
async fn container_two_first_names_at_the_same_time_name_each_maintainer_one_time() -> TestResult {
    let install = install("people_two_names", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let billing = add_project(&install, "Billing").await?;
    let mut viewers = Vec::new();
    for (number, role) in [(1, MAINTAINER), (2, VIEWER), (3, VIEWER)] {
        let person = person(&install, number).await?;
        changed(&mut ada, &billing, &person, role).await?;
        viewers.push(person);
    }
    let earlier = entries(&install).await?.len();
    let by_ada = change(&mut ada, &billing, &viewers[1], NAME);
    let by_grace = change(&mut grace, &billing, &viewers[2], NAME);
    for answer in at_the_same_time(&install, by_ada, by_grace).await? {
        assert_eq!(answer.status, 204, "{answer:?}");
    }
    let all = ["Person 1", "Person 2", "Person 3"];
    assert_eq!(approvers(&mut ada, &billing, true).await?, all);
    let new = entries_after(&install, earlier).await?;
    let mut named: Vec<_> = new
        .iter()
        .filter_map(|one| one.split(", ").nth(1))
        .collect();
    named.sort_unstable();
    assert_eq!(named, all, "{new:?}");
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}

/// A name and the end of the role at the same time: in each order, nobody without a role has a name.
#[tokio::test]
async fn container_a_name_that_waited_needs_the_role_of_that_moment() -> TestResult {
    let install = install("people_name_role", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let billing = add_project(&install, "Billing").await?;
    let viewer = person(&install, 1).await?;
    changed(&mut ada, &billing, &viewer, VIEWER).await?;
    let name = change(&mut ada, &billing, &viewer, NAME);
    let take = change(&mut grace, &billing, &viewer, NO_ROLE);
    let [name, take] = at_the_same_time(&install, name, take).await?;
    assert_eq!(take.status, 204, "{take:?}");
    assert!([204, 409].contains(&name.status), "{name:?}");
    assert_eq!(approvers(&mut ada, &billing, false).await?, [""; 0]);
    // The role that comes back has no name from before.
    changed(&mut ada, &billing, &viewer, VIEWER).await?;
    assert_eq!(approvers(&mut ada, &billing, false).await?, [""; 0]);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
