//! A person without the role, and a role that goes away while GitHub answers: nothing is saved, also no new name.

use serde_json::Value;

use super::{
    ENTRIES, PROJECT_ROWS, PROJECTS, add, added, connected, id, path, read, save_limits, test,
    until_locked,
};
use crate::github_connection::github::{Planted, TOKEN};
use crate::github_connection::{end, until};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, refusal, set_admin, signed_in};
use crate::project_people::{
    MAINTAINER, NO_ROLE, VIEWER, add_project, assert_hidden, change, changed,
};
use crate::{ADA, TestResult};

const LIMITS: &str = r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#;

#[tokio::test]
async fn container_a_person_without_the_role_learns_nothing_about_a_project() -> TestResult {
    let (install, mut ada, github, _) = connected("project_no_role").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, _) = signed_in(&install, GRACE).await?;
    let forbidden = (403, "forbidden".to_owned());
    let list = grace.get(PROJECTS).await?;
    let empty = r#"{"projects":[],"next_cursor":null}"#;
    assert_eq!((list.status, &*list.body), (200, empty));
    let answer = add(&mut grace, "Other", "acme/ledger").await?;
    assert_eq!(refusal(&answer), forbidden);

    // The same bytes for this Project and for one that nobody has, and also for an Admin who asks for that one.
    let mut unknown = project.clone();
    unknown["id"] = Value::from("019b7000-0000-7000-8000-000000000099");
    let expected = ada.get(&path(&unknown)).await?;
    assert_eq!(refusal(&expected), (404, "not_found".to_owned()));
    for project in [&project, &unknown] {
        let answers = [
            grace.get(&path(project)).await?,
            test(&mut grace, project).await?,
            save_limits(&mut grace, project, LIMITS).await?,
            save_limits(&mut grace, project, "{").await?,
        ];
        for answer in answers {
            assert_eq!((answer.status, &answer.body), (404, &expected.body));
        }
    }
    assert_eq!(read(&mut ada, &project).await?, project);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_role_lost_while_github_answers_saves_nothing() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_role_gone").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let forbidden = (403, "forbidden".to_owned());
    github.rename(billing, "acme/payments");
    // An add that would pass, one that would not, and a test that finds a new name.
    for (case, expected) in [
        ("acme/ledger", forbidden.clone()),
        ("acme/secret", forbidden),
        ("test", (404, "not_found".to_owned())),
    ] {
        set_admin(&install, &grace_id, true).await?;
        let before = github.received_for(TOKEN).len();
        github.hold();
        let ask = async {
            match case {
                "test" => test(&mut grace, &project).await,
                repository => add(&mut grace, "Other", repository).await,
            }
        };
        let take_role = async {
            let arrived = async || Ok(github.received_for(TOKEN).len() > before);
            until("the token", arrived).await?;
            set_admin(&install, &grace_id, false).await?;
            github.release();
            Ok(())
        };
        let (late, ()) = tokio::try_join!(ask, take_role)?;
        assert_eq!(refusal(&late), expected, "{case}");
    }
    assert_eq!(read(&mut ada, &project).await?, project, "no new name");
    assert_eq!(install.fixes.number(PROJECT_ROWS).await?, 1);
    assert_eq!(install.fixes.number(ENTRIES).await?, 1);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

/// The save of the limits waits for the row of the person, whose role goes away in the meantime.
#[tokio::test]
async fn container_limits_that_waited_check_the_role_again() -> TestResult {
    let (install, mut ada, github, _) = connected("project_limits_role").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    set_admin(&install, &grace_id, true).await?;
    let mut earlier = install.fixes.database.begin().await?;
    sqlx::query("LOCK TABLE projects.projects IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *earlier)
        .await?;
    // A lock of the row of Grace, so that the change of the role is not over when her save asks for it.
    sqlx::query("UPDATE access.people SET is_admin = false WHERE id = $1::uuid")
        .bind(&grace_id)
        .execute(&mut *earlier)
        .await?;
    let take_role = async {
        until_locked(&install, 1).await?;
        Ok(earlier.commit().await?)
    };
    let save = save_limits(&mut grace, &project, LIMITS);
    let (late, ()) = tokio::try_join!(save, take_role)?;
    assert_eq!(refusal(&late), (404, "not_found".to_owned()));
    until_waiting(&install, |requests| requests == 0).await?;
    assert_eq!(read(&mut ada, &project).await?, project);
    assert_eq!(install.fixes.number(ENTRIES).await?, 1);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

/// A Maintainer who has no role any more, or who is only a Viewer now, while GitHub answers to the test. A test that
/// fails has a result too, which must not be saved either.
#[tokio::test]
async fn container_a_test_of_a_maintainer_who_lost_the_role_saves_nothing() -> TestResult {
    let (install, mut ada, github, billing) = connected("project_test_maintainer").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    // The role in another Project stays, and does not count here.
    let other = add_project(&install, "Ledger").await?;
    changed(&mut ada, &other, &grace_id, MAINTAINER).await?;
    github.rename(billing, "acme/payments");
    for (later, has_failed) in [(NO_ROLE, false), (VIEWER, false), (NO_ROLE, true)] {
        if has_failed {
            github.plant(TOKEN, Planted::Status(500));
        }
        changed(&mut ada, id(&project), &grace_id, MAINTAINER).await?;
        let before = github.received_for(TOKEN).len();
        github.hold();
        let take_role = async {
            let arrived = async || Ok(github.received_for(TOKEN).len() > before);
            until("the token", arrived).await?;
            changed(&mut ada, id(&project), &grace_id, later).await?;
            github.release();
            Ok(())
        };
        let (late, ()) = tokio::try_join!(test(&mut grace, &project), take_role)?;
        assert_hidden(&late, later);
        let after = read(&mut ada, &project).await?;
        assert_eq!(
            after, project,
            "{later} {has_failed}: no new name or result"
        );
    }
    // With the role, the same test saves its failure, so the last case above had one to save.
    changed(&mut ada, id(&project), &grace_id, MAINTAINER).await?;
    let failed = test(&mut grace, &project).await?;
    assert_eq!(failed.json()?["connection"]["reason"], "github_failed");
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_limits_of_a_maintainer_who_lost_the_role_in_the_wait_are_not_saved() -> TestResult
{
    let (install, mut ada, github, _) = connected("project_limits_maintainer").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    // The role in another Project stays, and does not count here.
    let other = add_project(&install, "Ledger").await?;
    changed(&mut ada, &other, &grace_id, MAINTAINER).await?;
    for later in [
        "DELETE FROM access.project_roles WHERE person_id = $1::uuid AND project_id = $2::uuid",
        "UPDATE access.project_roles SET role = 'viewer' WHERE person_id = $1::uuid AND project_id = $2::uuid",
    ] {
        changed(&mut ada, id(&project), &grace_id, MAINTAINER).await?;
        let mut earlier = install.fixes.database.begin().await?;
        sqlx::query("LOCK TABLE projects.projects IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *earlier)
            .await?;
        let taken = sqlx::query(later).bind(&grace_id).bind(id(&project));
        let taken = taken.execute(&mut *earlier);
        assert_eq!(taken.await?.rows_affected(), 1);
        let take_role = async {
            until_locked(&install, 1).await?;
            Ok(earlier.commit().await?)
        };
        let save = save_limits(&mut grace, &project, LIMITS);
        let (late, ()) = tokio::try_join!(save, take_role)?;
        assert_hidden(&late, later);
        assert_eq!(read(&mut ada, &project).await?, project, "{later}");
    }
    let saved = "SELECT count(*) FROM access.audit_entries WHERE action = 'project_limits_changed'";
    assert_eq!(install.fixes.number(saved).await?, 0);
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}

/// A save that checked the role keeps it until its commit, so the end of the role waits for the save.
#[tokio::test]
async fn container_the_end_of_a_role_waits_for_a_save_that_checked_it() -> TestResult {
    let (install, mut ada, github, _) = connected("project_limits_first").await?;
    let project = added(&mut ada, "Billing", "acme/billing").await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    changed(&mut ada, id(&project), &grace_id, MAINTAINER).await?;
    // The save stops at this row, which is after its check of the role.
    let mut other = install.fixes.database.begin().await?;
    sqlx::query("SELECT id FROM projects.projects FOR UPDATE")
        .execute(&mut *other)
        .await?;
    let take_role = async {
        until_locked(&install, 1).await?;
        change(&mut ada, id(&project), &grace_id, NO_ROLE).await
    };
    let go_on = async {
        until_locked(&install, 2).await?;
        Ok(other.commit().await?)
    };
    let save = save_limits(&mut grace, &project, LIMITS);
    let (saved, taken, ()) = tokio::try_join!(save, take_role, go_on)?;
    assert_eq!((saved.status, taken.status), (200, 204), "{saved:?}");
    let newest =
        "SELECT action FROM access.audit_entries ORDER BY created_at DESC, id DESC LIMIT 2";
    let newest: Vec<String> = sqlx::query_scalar(newest)
        .fetch_all(&install.fixes.database)
        .await?;
    assert_eq!(newest, ["project_role_taken", "project_limits_changed"]);
    let late = save_limits(&mut grace, &project, LIMITS).await?;
    assert_hidden(&late, "after the end of the role");
    end(install, &github, &[&ada, &grace], &[ADA, GRACE]).await
}
