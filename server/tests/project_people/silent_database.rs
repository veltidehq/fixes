//! When the database does not answer, each operation about roles in a Project says so in less than 5 s, and saves nothing later.

use std::time::{Duration, Instant};

use super::{MAINTAINER, VIEWER, add_project, change, changed, entries, people_path, role_rows};
use crate::people_access::role_changes::until_waiting;
use crate::people_access::{GRACE, PEOPLE_LIST, end, refusal, signed_in};
use crate::projects::PROJECTS;
use crate::{ADA, ME, TestResult, install};

#[tokio::test]
async fn container_each_operation_about_roles_gives_up_on_a_silent_database() -> TestResult {
    let install = install("people_silent", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let billing = add_project(&install, "Billing").await?;
    changed(&mut ada, &billing, &grace_id, VIEWER).await?;
    let (rows, before) = (role_rows(&install).await?, entries(&install).await?);
    let list = people_path(&billing);
    let search = format!("{PEOPLE_LIST}?without_role_in={billing}");

    // With the first lock, no request learns who asks. With the others, the session is known and the work waits.
    for (lock, reads) in [
        (
            "LOCK TABLE access.project_roles IN ACCESS EXCLUSIVE MODE",
            &[ME, PROJECTS, &list, &search][..],
        ),
        (
            "LOCK TABLE projects.projects IN ACCESS EXCLUSIVE MODE",
            &[PROJECTS, &list],
        ),
        (
            "LOCK TABLE access.project_roles IN SHARE ROW EXCLUSIVE MODE",
            &[],
        ),
    ] {
        let mut other = install.fixes.database.begin().await?;
        sqlx::query(lock).execute(&mut *other).await?;
        for path in reads.iter().copied().chain(["the change"]) {
            let begin = Instant::now();
            let answer = match path {
                "the change" => change(&mut ada, &billing, &grace_id, MAINTAINER).await?,
                path => ada.get(path).await?,
            };
            let case = format!("{path}: {lock}");
            assert_eq!(refusal(&answer), (503, "not_ready".to_owned()), "{case}");
            assert!(begin.elapsed() < Duration::from_secs(5), "{case}");
            // PostgreSQL gave up too, so a new try keeps no other connection. The question for the session has no such limit.
            if !reads.contains(&ME) {
                until_waiting(&install, |requests| requests == 0).await?;
            }
        }
        other.commit().await?;
        until_waiting(&install, |requests| requests == 0).await?;
    }
    assert_eq!(role_rows(&install).await?, rows, "nothing is saved late");
    assert_eq!(entries(&install).await?, before);
    changed(&mut ada, &billing, &grace_id, MAINTAINER).await?;
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
