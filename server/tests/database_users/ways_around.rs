//! The server's user cannot change the audit record, and it has no way around the protection (Portfolio item 129).

use super::{NO_RIGHT, attempt, refusal};
use crate::audit_record::protected::rows;
use crate::people_access::{GRACE, change_role, end, signed_in};
use crate::{ADA, TestResult, install};

const ENTRIES: &str = "access.audit_entries";
/// A change of rows. The trigger refuses it for each user, so the message must name the rights.
const ROW_CHANGES: [&str; 3] = [
    "UPDATE access.audit_entries SET person_name = 'Mallory'",
    "DELETE FROM access.audit_entries",
    "TRUNCATE access.audit_entries",
];
/// Ways around the trigger. `{owner}` and `{server}` are the two users.
/// The second text is `owner` or `superuser`: the user for which the statement works.
const WAYS_AROUND: [(&str, &str); 12] = [
    // The two ways of item 129: each one changes or opens the entries, and the trigger looks as before.
    (
        "ALTER TABLE access.audit_entries ALTER COLUMN person_name TYPE text USING 'Mallory'",
        "owner",
    ),
    (
        "CREATE OR REPLACE FUNCTION access.refuse_change_of_audit_entries() RETURNS trigger
         LANGUAGE plpgsql AS 'BEGIN RETURN NULL; END'",
        "owner",
    ),
    (
        "ALTER TABLE access.audit_entries DISABLE TRIGGER audit_entries_stay",
        "owner",
    ),
    (
        "DROP TRIGGER audit_entries_stay ON access.audit_entries",
        "owner",
    ),
    ("DROP TABLE access.audit_entries", "owner"),
    ("DROP SCHEMA access CASCADE", "owner"),
    (
        "CREATE TRIGGER later BEFORE INSERT ON access.audit_entries
         FOR EACH ROW EXECUTE FUNCTION access.refuse_change_of_audit_entries()",
        "owner",
    ),
    (
        "CREATE RULE later AS ON INSERT TO access.audit_entries DO INSTEAD NOTHING",
        "owner",
    ),
    ("SET LOCAL ROLE {owner}", "owner"),
    (
        "ALTER TABLE access.audit_entries OWNER TO {server}",
        "superuser",
    ),
    (
        "ALTER FUNCTION access.refuse_change_of_audit_entries() OWNER TO {server}",
        "superuser",
    ),
    // Switches the usual triggers off, and with a small change of the migration also this one.
    ("SET LOCAL session_replication_role = replica", "superuser"),
];

#[tokio::test]
async fn container_the_server_user_cannot_change_the_audit_record_or_its_protection() -> TestResult
{
    let install = install("server_user_audit", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    let entries = rows(&install, ENTRIES).await?;
    assert_eq!(entries.len(), 2, "the first Admin and the role of Grace");
    let made = &install.fixes.made;

    for statement in ROW_CHANGES {
        let refused = attempt(&made.server_url, statement).await?;
        let (code, message) = refusal(&refused);
        assert_eq!(code.as_deref(), Some(NO_RIGHT), "{statement}: {message}");
        // Not the text of the trigger: the user has no right, so the trigger is the second protection.
        assert!(
            message.starts_with("permission denied"),
            "{statement}: {message}"
        );
    }
    for (statement, works_for) in WAYS_AROUND {
        let statement = statement
            .replace("{owner}", &made.owner())
            .replace("{server}", &made.server_user());
        let other_user = match works_for {
            "owner" => &made.owner_url,
            _ => &made.superuser_url,
        };
        // The statement works for a user with the rights, so the refusal below is not a mistake in the statement.
        attempt(other_user, &statement).await??;
        let refused = attempt(&made.server_url, &statement).await?;
        let (code, message) = refusal(&refused);
        assert_eq!(code.as_deref(), Some(NO_RIGHT), "{statement}: {message}");
    }
    assert_eq!(rows(&install, ENTRIES).await?, entries);
    let trigger = "SELECT tgenabled::text FROM pg_trigger WHERE tgname = 'audit_entries_stay'";
    let trigger: String = sqlx::query_scalar(trigger)
        .fetch_one(&install.fixes.database)
        .await?;
    assert_eq!(trigger, "A", "the trigger is there, with ALWAYS");

    // The server still adds an entry, and the entries from before it stay as they were.
    let taken = change_role(&mut ada, &grace_id, false).await?;
    assert_eq!(taken.status, 200, "{taken:?}");
    let after = rows(&install, ENTRIES).await?;
    assert_eq!(after.len(), 3);
    assert!(entries.iter().all(|entry| after.contains(entry)));
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
