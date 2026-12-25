//! A change and its entry are saved together. When one of them fails, the other one is not saved.

use std::time::{Duration, Instant};

use super::entries;
use crate::identity_provider::Token;
use crate::people_access::{GRACE, change_role, end, people_rows, refusal, signed_in};
use crate::{ADA, PEOPLE, SESSIONS, TestResult, failure, install};

pub(crate) const REFUSAL: &str =
    "CREATE FUNCTION access.planted_refusal() RETURNS trigger LANGUAGE plpgsql
     AS $$ BEGIN RAISE EXCEPTION 'planted by a test'; END $$";
/// PostgreSQL writes no row and reports no error.
pub(crate) const LOSS: &str =
    "CREATE FUNCTION access.planted_loss() RETURNS trigger LANGUAGE plpgsql
     AS $$ BEGIN RETURN NULL; END $$";

/// A failure that the test plants in the database, and the statement that removes it.
pub(crate) struct Planted {
    pub(crate) name: &'static str,
    pub(crate) plant: &'static str,
    pub(crate) remove: &'static str,
}

pub(crate) const ENTRY_FAILS: Planted = Planted {
    name: "the entry fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries
         FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};
pub(crate) const ENTRY_IS_LOST: Planted = Planted {
    name: "the entry is not written, and PostgreSQL gives no error",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.audit_entries
         FOR EACH ROW EXECUTE FUNCTION access.planted_loss()",
    remove: "DROP TRIGGER planted ON access.audit_entries",
};
/// Fails at the commit, which is after the entry.
const COMMIT_FAILS: Planted = Planted {
    name: "the commit fails after the entry",
    plant: "CREATE CONSTRAINT TRIGGER planted AFTER INSERT OR UPDATE OF is_admin ON access.people
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.people",
};
const SESSION_FAILS: Planted = Planted {
    name: "the new session fails",
    plant: "CREATE TRIGGER planted BEFORE INSERT ON access.sessions
         FOR EACH ROW EXECUTE FUNCTION access.planted_refusal()",
    remove: "DROP TRIGGER planted ON access.sessions",
};
const DELETION: &str = "CREATE FUNCTION access.planted_deletion() RETURNS trigger LANGUAGE plpgsql
     AS $$ BEGIN DELETE FROM access.people WHERE id = NEW.id; RETURN NULL; END $$";
/// An entry of a role change needs a changed person, and never becomes one without a person.
const SUBJECT_IS_GONE: Planted = Planted {
    name: "the changed person is gone before the entry",
    plant: "CREATE TRIGGER planted AFTER UPDATE OF is_admin ON access.people
         FOR EACH ROW EXECUTE FUNCTION access.planted_deletion()",
    remove: "DROP TRIGGER planted ON access.people",
};

#[tokio::test]
async fn container_a_change_and_its_entry_are_saved_together() -> TestResult {
    let install = install("audit_together", "ada@example.com").await?;
    let database = &install.fixes.database;
    for function in [REFUSAL, LOSS, DELETION] {
        sqlx::query(function).execute(database).await?;
    }

    // The first Admin: the sign-in fails, and no person, session, role or entry is saved.
    let mut browsers = Vec::new();
    for planted in [ENTRY_FAILS, ENTRY_IS_LOST, COMMIT_FAILS, SESSION_FAILS] {
        sqlx::query(planted.plant).execute(database).await?;
        let mut browser = install.fixes.browser();
        let back = install.sign_in(&mut browser, ADA, Token::Good, "/").await?;
        let expected = ("server".to_owned(), "/".to_owned());
        assert_eq!(failure(&back)?, expected, "{}", planted.name);
        assert_eq!(install.fixes.number(PEOPLE).await?, 0, "{}", planted.name);
        assert_eq!(install.fixes.number(SESSIONS).await?, 0, "{}", planted.name);
        assert_eq!(entries(&install).await?, [], "{}", planted.name);
        sqlx::query(planted.remove).execute(database).await?;
        browsers.push(browser);
    }
    // A sign-in that gives no role needs no entry, so the entry was the cause of the failures above.
    sqlx::query(ENTRY_FAILS.plant).execute(database).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    sqlx::query(ENTRY_FAILS.remove).execute(database).await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = entries(&install).await?;
    assert_eq!(first.len(), 1, "{first:?}");

    // A role change: 503, and the role stays.
    for planted in [ENTRY_FAILS, ENTRY_IS_LOST, COMMIT_FAILS, SUBJECT_IS_GONE] {
        sqlx::query(planted.plant).execute(database).await?;
        let before = people_rows(&install).await?;
        let start = Instant::now();
        let answer = change_role(&mut ada, &grace_id, true).await?;
        let expected = (503, "not_ready".to_owned());
        assert_eq!(refusal(&answer), expected, "{}", planted.name);
        // The page waits 5 s before it says that Fixes gave no answer.
        assert!(start.elapsed() < Duration::from_secs(5), "{}", planted.name);
        assert_eq!(people_rows(&install).await?, before, "{}", planted.name);
        assert_eq!(entries(&install).await?, first, "{}", planted.name);
        // A change to the value that is already there writes nothing, so it passes.
        let same = change_role(&mut ada, &grace_id, false).await?;
        assert_eq!(same.status, 200, "{}: {same:?}", planted.name);
        sqlx::query(planted.remove).execute(database).await?;
    }
    // The same change without a planted failure passes, so each refusal had that cause.
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    assert_eq!(entries(&install).await?.len(), 2);

    let mut browsers: Vec<_> = browsers.iter().collect();
    browsers.extend([&ada, &grace]);
    end(install, &browsers, &[ADA, GRACE]).await
}
