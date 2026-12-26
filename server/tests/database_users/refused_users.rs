//! The users that `serve` and `migrate` refuse: each one that can go around the protection of the audit record.

use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;

use crate::TestResult;
use crate::running_fixes::{Database, Fixes, ended_well, refusal_of};

const SERVER_SETTING: &str = "FIXES_SERVER_DATABASE_URL";
/// Each object whose owner can change the audit record. `{database}` is the database of the test.
const OBJECTS: [&str; 4] = [
    "TABLE access.audit_entries",
    "FUNCTION access.refuse_change_of_audit_entries()",
    "SCHEMA access",
    "DATABASE {database}",
];

async fn run(database: &PgPool, statement: String) -> TestResult {
    sqlx::query(AssertSqlSafe(statement))
        .execute(database)
        .await?;
    Ok(())
}

/// `serve` says what the user can do and which setting names the user.
fn assert_names_the_user(cause: &str, case: &str) {
    assert!(cause.contains("audit record"), "{case}: {cause}");
    let names_the_setting = cause.contains("DATABASE_URL") && !cause.contains(SERVER_SETTING);
    assert!(names_the_setting, "{case}: {cause}");
}

#[tokio::test]
async fn container_serve_refuses_a_user_that_can_change_the_audit_record() -> TestResult {
    let mut fixes = Fixes::start("serve_refused_users", None).await?;
    let (owner, server_user) = (fixes.made.owner(), fixes.made.server_user());
    let member = fixes.made.add_user("member").await?;
    run(
        &fixes.database,
        format!("GRANT {owner} TO {}_member", fixes.made.name),
    )
    .await?;
    let wrong = [
        ("the owner", fixes.made.owner_url.clone()),
        ("a member of the role of the owner", member),
        ("a superuser", fixes.made.superuser_url.clone()),
    ];
    for (case, user) in &wrong {
        let cause = fixes.start_again_refused(&[("DATABASE_URL", user)]).await?;
        assert_names_the_user(&cause, case);
    }

    // A user with the rights of the server's user, which owns one object at a time.
    let other = fixes.made.add_user("other").await?;
    let other_user = format!("{}_other", fixes.made.name);
    run(
        &fixes.database,
        format!("GRANT {server_user} TO {other_user}"),
    )
    .await?;
    for object in OBJECTS {
        let object = object.replace("{database}", &fixes.made.name);
        run(
            &fixes.database,
            format!("ALTER {object} OWNER TO {other_user}"),
        )
        .await?;
        let cause = fixes
            .start_again_refused(&[("DATABASE_URL", &other)])
            .await?;
        assert_names_the_user(&cause, &object);
        run(&fixes.database, format!("ALTER {object} OWNER TO {owner}")).await?;
    }
    // Without such an object the same user starts, so each refusal above came from the one object.
    fixes.start_again_with(&[("DATABASE_URL", &other)]).await?;
    let server_url = fixes.made.server_url.clone();
    fixes
        .start_again_with(&[("DATABASE_URL", &server_url)])
        .await?;
    fixes.stop().await?;
    Ok(())
}

/// Each table of Fixes and each schema with the rights that somebody has on it.
async fn all_rights(database: &PgPool) -> TestResult<Vec<String>> {
    let rights = "SELECT format('%s %s', class.oid::regclass, class.relacl)
         FROM pg_class AS class JOIN pg_namespace AS schema ON schema.oid = class.relnamespace
         WHERE schema.nspname !~ '^pg_' AND schema.nspname <> 'information_schema'
         UNION ALL SELECT format('schema %s %s', nspname, nspacl) FROM pg_namespace
         WHERE nspname !~ '^pg_' AND nspname <> 'information_schema' ORDER BY 1";
    Ok(sqlx::query_scalar(rights).fetch_all(database).await?)
}

#[tokio::test]
async fn container_migrate_refuses_a_wrong_server_user_and_changes_nothing() -> TestResult {
    let made = Database::create("migrate_refused_users").await?;
    let member = made.add_user("member").await?;
    let member_of_the_owner = format!("GRANT {} TO {}_member", made.owner(), made.name);
    run(&made.superuser, member_of_the_owner).await?;
    let wrong = [
        ("the owner", made.owner_url.clone()),
        ("a member of the role of the owner", member),
        ("a superuser", made.superuser_url.clone()),
        ("a user that does not exist", made.address_of_nobody()),
    ];
    // Only the schema `public` of a new database, because the check comes before the first migration.
    let empty = all_rights(&made.superuser).await?;
    assert_eq!(empty.len(), 1, "{empty:?}");
    for (case, server_user) in &wrong {
        let stopped = made.migrate_as(&made.owner_url, server_user).await?;
        let cause = refusal_of(&stopped)?;
        assert!(cause.contains(SERVER_SETTING), "{case}: {cause}");
        assert_eq!(all_rights(&made.superuser).await?, empty, "{case}");
    }

    // The same mistake in the Secret at an upgrade: no right changes.
    ended_well(&made.migrate().await?)?;
    let installed = all_rights(&made.superuser).await?;
    assert!(installed.len() > empty.len(), "{installed:?}");
    for (case, server_user) in &wrong {
        let stopped = made.migrate_as(&made.owner_url, server_user).await?;
        let cause = refusal_of(&stopped)?;
        assert!(cause.contains(SERVER_SETTING), "{case}: {cause}");
        assert_eq!(all_rights(&made.superuser).await?, installed, "{case}");
    }
    made.remove().await
}
