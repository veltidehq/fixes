//! A change of the people of a Project and all its entries are saved together. When one fails, nothing is saved.

use std::time::{Duration, Instant};

use super::{MAINTAINER, NAME, NO_ROLE, REMOVE_NAME, VIEWER};
use super::{add_project, change, changed, entries, person, role_rows};
use crate::audit_record::saved_together::{ENTRY_FAILS, ENTRY_IS_LOST, LOSS, Planted, REFUSAL};
use crate::people_access::{end, refusal, signed_in};
use crate::{ADA, TestResult, install};

/// Only the second kind of entry of a change fails, so the first one is written already.
const NAME_ENTRY_FAILS: Planted = Planted {
    name: "the entry about the name fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
         WHEN (NEW.action = 'approver_removed') EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};
/// The entry of a Maintainer whom the first name of another person also names.
const MAINTAINER_ENTRY_FAILS: Planted = Planted {
    name: "the entry about a Maintainer fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries FOR EACH ROW
         WHEN (NEW.subject_name = 'Person 1') EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};

#[tokio::test]
async fn container_a_change_and_each_of_its_entries_are_saved_together() -> TestResult {
    let install = install("people_together", "ada@example.com").await?;
    let database = &install.fixes.database;
    for function in [REFUSAL, LOSS] {
        sqlx::query(function).execute(database).await?;
    }
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let billing = add_project(&install, "Billing").await?;
    let maintainer = person(&install, 1).await?;
    let viewer = person(&install, 2).await?;
    let new = person(&install, 3).await?;
    changed(&mut ada, &billing, &maintainer, MAINTAINER).await?;
    changed(&mut ada, &billing, &viewer, VIEWER).await?;

    // Each change passes after its failures, so each one starts from the state that the one before left.
    let always = [ENTRY_FAILS, ENTRY_IS_LOST];
    for (person, body, more, count) in [
        (&new, VIEWER, None, 1),
        (&new, MAINTAINER, None, 1),
        (&new, NO_ROLE, None, 1),
        // The first name: also the Maintainer gets one.
        (&viewer, NAME, Some(MAINTAINER_ENTRY_FAILS), 2),
        (&maintainer, VIEWER, Some(NAME_ENTRY_FAILS), 2),
        (&maintainer, NAME, None, 1),
        (&maintainer, REMOVE_NAME, None, 1),
        (&viewer, NO_ROLE, Some(NAME_ENTRY_FAILS), 2),
    ] {
        let (rows, before) = (role_rows(&install).await?, entries(&install).await?);
        for planted in always.iter().chain(&more) {
            let case = format!("{body}: {}", planted.name);
            sqlx::query(planted.plant).execute(database).await?;
            let start = Instant::now();
            let answer = change(&mut ada, &billing, person, body).await?;
            sqlx::query(planted.remove).execute(database).await?;
            assert_eq!(refusal(&answer), (503, "not_ready".to_owned()), "{case}");
            // The page waits 5 s before it says that Fixes gave no answer.
            assert!(start.elapsed() < Duration::from_secs(5), "{case}");
            assert_eq!(role_rows(&install).await?, rows, "{case}");
            assert_eq!(entries(&install).await?, before, "{case}");
        }
        // The same change without a planted failure passes, so each refusal had that cause.
        changed(&mut ada, &billing, person, body).await?;
        assert_ne!(role_rows(&install).await?, rows, "{body}");
        let after = entries(&install).await?.len();
        assert_eq!(after - before.len(), count, "{body}");
    }
    end(install, &[&ada], &[ADA]).await
}
