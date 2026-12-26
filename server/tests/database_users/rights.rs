//! What the server's user can do in the database: its work, and nothing that changes the audit record (Portfolio item 129).

use sqlx::{AssertSqlSafe, Connection, PgConnection};

use super::{NO_RIGHT, attempt, refusal, table_rights};
use crate::audit_record::protected::rows;
use crate::people_access::{GRACE, change_role, end, signed_in};
use crate::running_fixes::{Database, Fixes, ended_well};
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

/// The rights that `migrate` gives for a table, by the name of the table.
fn expected_rights(table: &str) -> String {
    let rights = match table {
        "access.audit_entries" => "INSERT,SELECT",
        "public._sqlx_migrations" => "SELECT",
        _ => "DELETE,INSERT,SELECT,UPDATE",
    };
    format!("{table}: {rights}")
}

async fn assert_rights(fixes: &Fixes, tables: &[&str], schemas: &[&str]) -> TestResult {
    let user = fixes.made.server_user();
    let rights = table_rights(&fixes.database, &user).await?;
    let names: Vec<_> = rights
        .iter()
        .filter_map(|one| one.split_once(": "))
        .map(|(table, _)| table)
        .collect();
    for table in tables {
        assert!(names.contains(table), "{table} is not in {names:?}");
    }
    let expected: Vec<_> = names.iter().map(|table| expected_rights(table)).collect();
    assert_eq!(rights, expected);

    let of_schemas = "SELECT format('%s: %s %s', nspname, has_schema_privilege($1, oid, 'USAGE'),
             has_schema_privilege($1, oid, 'CREATE'))
         FROM pg_namespace WHERE nspname = ANY($2) ORDER BY 1";
    let of_schemas: Vec<String> = sqlx::query_scalar(of_schemas)
        .bind(&user)
        .bind(schemas)
        .fetch_all(&fixes.database)
        .await?;
    let expected: Vec<_> = schemas
        .iter()
        .map(|schema| format!("{schema}: t f"))
        .collect();
    assert_eq!(
        of_schemas, expected,
        "the use of a schema, and no new object"
    );
    Ok(())
}

#[tokio::test]
async fn container_migrate_gives_the_server_user_only_the_rights_that_fixes_needs() -> TestResult {
    let fixes = Fixes::start("server_user_rights", None).await?;
    let made = &fixes.made;
    let tables = [
        "access.audit_entries",
        "access.people",
        "access.sessions",
        "agent.model_settings",
        "public._sqlx_migrations",
        "secrets.credentials",
    ];
    assert_rights(&fixes, &tables, &["access", "agent", "public", "secrets"]).await?;
    let no_new_schema = "SELECT has_database_privilege($1, current_database(), 'CREATE')";
    let can_create: bool = sqlx::query_scalar(no_new_schema)
        .bind(made.server_user())
        .fetch_one(&fixes.database)
        .await?;
    assert!(!can_create, "the server's user can make a schema");

    // A later version makes a table, a schema and a sequence. And somebody gave a right on the entries by hand.
    let mut owner = PgConnection::connect(&made.owner_url).await?;
    let server_user = made.server_user();
    for statement in [
        "CREATE TABLE access.later (word text)".to_owned(),
        "CREATE SCHEMA later_module".to_owned(),
        "CREATE TABLE later_module.things (id serial PRIMARY KEY, word text)".to_owned(),
        format!("GRANT UPDATE, DELETE, TRUNCATE ON access.audit_entries TO {server_user}"),
    ] {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&mut owner)
            .await?;
    }
    owner.close().await?;
    let before = table_rights(&fixes.database, &server_user).await?;
    for expected in [
        "access.audit_entries: DELETE,INSERT,SELECT,TRUNCATE,UPDATE",
        "access.later: ",
        "later_module.things: ",
    ] {
        assert!(before.iter().any(|one| one == expected), "{before:?}");
    }

    // The rights come again with each run, while the server runs.
    ended_well(&made.migrate().await?)?;
    let tables = [&tables[..], &["access.later", "later_module.things"]].concat();
    let schemas = ["access", "agent", "later_module", "public", "secrets"];
    assert_rights(&fixes, &tables, &schemas).await?;
    // The number of a row comes from a sequence, which has rights of its own.
    let add = "INSERT INTO later_module.things (word) VALUES ('a')";
    attempt(&made.server_url, add).await??;
    fixes.stop().await?;
    Ok(())
}

/// With a superuser as the owner, `migrate` must not take the schemas of PostgreSQL for schemas of Fixes.
#[tokio::test]
async fn container_a_superuser_as_the_owner_gives_no_right_on_postgresql_itself() -> TestResult {
    let made = Database::create("superuser_as_owner").await?;
    ended_well(
        &made
            .migrate_as(&made.superuser_url, &made.server_url)
            .await?,
    )?;
    let rights = table_rights(&made.superuser, &made.server_user()).await?;
    let people = "access.people: DELETE,INSERT,SELECT,UPDATE".to_owned();
    assert!(rights.contains(&people), "{rights:?}");

    let on_the_system = "SELECT format('%s %s', class.oid::regclass, one)
         FROM pg_class AS class JOIN pg_namespace AS schema ON schema.oid = class.relnamespace,
             unnest(ARRAY['INSERT', 'UPDATE', 'DELETE', 'TRUNCATE', 'REFERENCES', 'TRIGGER']) AS one
         WHERE (schema.nspname ~ '^pg_' OR schema.nspname = 'information_schema')
             AND class.relkind IN ('r', 'v', 'm', 'p') AND has_table_privilege($1, class.oid, one)
         ORDER BY 1";
    // PostgreSQL gives some rights to everybody, so a user without any right of Fixes has the same ones.
    made.add_user("stranger").await?;
    let mut rights = Vec::new();
    for user in [made.server_user(), format!("{}_stranger", made.name)] {
        let of_the_user: Vec<String> = sqlx::query_scalar(on_the_system)
            .bind(user)
            .fetch_all(&made.superuser)
            .await?;
        rights.push(of_the_user);
    }
    assert_eq!(rights[0], rights[1], "rights on tables of PostgreSQL");
    let in_the_system = "SELECT nspname::text FROM pg_namespace
         WHERE (nspname ~ '^pg_' OR nspname = 'information_schema')
             AND has_schema_privilege($1, oid, 'CREATE')";
    let in_the_system: Vec<String> = sqlx::query_scalar(in_the_system)
        .bind(made.server_user())
        .fetch_all(&made.superuser)
        .await?;
    assert_eq!(
        in_the_system, [""; 0],
        "new objects in a schema of PostgreSQL"
    );

    // The password hashes of each user. A superuser reads them, so the statement is good.
    let hashes = "SELECT rolpassword FROM pg_authid";
    attempt(&made.superuser_url, hashes).await??;
    let refused = attempt(&made.server_url, hashes).await?;
    let (code, message) = refusal(&refused);
    assert_eq!(code.as_deref(), Some(NO_RIGHT), "{message}");
    made.remove().await
}
