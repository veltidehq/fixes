//! The users that `serve` and `migrate` refuse: each one that can go around the protection of the audit record.

use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;

use crate::TestResult;
use crate::running_fixes::{Database, Fixes, ended_well, refusal_of};

const SERVER_SETTING: &str = "FIXES_SERVER_DATABASE_URL";
const CAN_CHANGE: &str = "can change the audit record";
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

/// A user that is no superuser itself, but can become one with SET ROLE.
async fn member_of_a_superuser(made: &Database) -> TestResult<String> {
    made.add_user("strong").await?;
    let user = made.add_user("climbs").await?;
    let name = &made.name;
    run(
        &made.superuser,
        format!("ALTER ROLE {name}_strong SUPERUSER"),
    )
    .await?;
    let grant = format!("GRANT {name}_strong TO {name}_climbs");
    run(&made.superuser, grant).await?;
    Ok(user)
}

/// A user that has no right of the owner itself, but can become the owner with SET ROLE.
async fn only_becomes_the_owner(made: &Database) -> TestResult<String> {
    let user = made.add_user("becomes_owner").await?;
    let (name, owner) = (&made.name, made.owner());
    let grant = format!("GRANT {owner} TO {name}_becomes_owner WITH INHERIT FALSE");
    run(&made.superuser, grant).await?;
    Ok(user)
}

/// A user that has the rights of the owner at once, but cannot use SET ROLE.
async fn only_has_the_rights_of_the_owner(made: &Database) -> TestResult<String> {
    let user = made.add_user("has_rights").await?;
    let (name, owner) = (&made.name, made.owner());
    let grant = format!("GRANT {owner} TO {name}_has_rights WITH INHERIT TRUE, SET FALSE");
    run(&made.superuser, grant).await?;
    Ok(user)
}

/// PostgreSQL names these three roles as ways to become a superuser.
async fn members_of_strong_roles(made: &Database) -> TestResult<Vec<(&'static str, String)>> {
    let mut members = Vec::new();
    for (kind, role) in [
        ("runs_programs", "pg_execute_server_program"),
        ("reads_files", "pg_read_server_files"),
        ("writes_files", "pg_write_server_files"),
    ] {
        members.push((role, made.add_user(kind).await?));
        let grant = format!("GRANT {role} TO {}_{kind}", made.name);
        run(&made.superuser, grant).await?;
    }
    Ok(members)
}

/// A login that starts as the server's user. RESET ROLE and SET ROLE make it the owner again.
async fn owner_behind_another_role(made: &Database) -> TestResult<String> {
    let user = made.add_user("hidden").await?;
    let (name, owner, server_user) = (&made.name, made.owner(), made.server_user());
    for statement in [
        format!("GRANT {owner}, {server_user} TO {name}_hidden"),
        format!("ALTER ROLE {name}_hidden SET role = '{server_user}'"),
    ] {
        run(&made.superuser, statement).await?;
    }
    Ok(user)
}

/// `serve` says what the user can do and which setting names the user, but not the user itself.
fn assert_serve_names_the_setting(cause: &str, case: &str, made: &Database) {
    assert!(cause.contains("audit record"), "{case}: {cause}");
    let names_the_setting = cause.contains("DATABASE_URL") && !cause.contains(SERVER_SETTING);
    assert!(names_the_setting, "{case}: {cause}");
    assert!(!cause.contains(&made.name), "{case}: {cause}");
}

/// Runs `migrate`, which must stop. Its cause names the problem and the setting of the server's user, and no value.
async fn assert_migrate_refuses(
    made: &Database,
    server_user: &str,
    case: &str,
    problem: &str,
) -> TestResult {
    let stopped = made.migrate_as(&made.owner_url, server_user).await?;
    let cause = refusal_of(&stopped)?;
    assert!(cause.contains(problem), "{case}: {cause}");
    assert!(cause.contains(SERVER_SETTING), "{case}: {cause}");
    assert!(!cause.contains(&made.name), "{case}: {cause}");
    Ok(())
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
    let mut wrong = vec![
        ("the owner", fixes.made.owner_url.clone()),
        ("a member of the role of the owner", member),
        (
            "a user that can only become the owner",
            only_becomes_the_owner(&fixes.made).await?,
        ),
        (
            "a user that only has the rights of the owner",
            only_has_the_rights_of_the_owner(&fixes.made).await?,
        ),
        ("a superuser", fixes.made.superuser_url.clone()),
        (
            "a member of a superuser",
            member_of_a_superuser(&fixes.made).await?,
        ),
        (
            "a member of the owner that starts with another role",
            owner_behind_another_role(&fixes.made).await?,
        ),
    ];
    wrong.extend(members_of_strong_roles(&fixes.made).await?);
    for (case, user) in &wrong {
        let cause = fixes.start_again_refused(&[("DATABASE_URL", user)]).await?;
        assert_serve_names_the_setting(&cause, case, &fixes.made);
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
        assert_serve_names_the_setting(&cause, &object, &fixes.made);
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
    let mut wrong = vec![
        ("the owner", made.owner_url.clone(), CAN_CHANGE),
        ("a member of the role of the owner", member, CAN_CHANGE),
        (
            "a user that can only become the owner",
            only_becomes_the_owner(&made).await?,
            CAN_CHANGE,
        ),
        (
            "a user that only has the rights of the owner",
            only_has_the_rights_of_the_owner(&made).await?,
            CAN_CHANGE,
        ),
        ("a superuser", made.superuser_url.clone(), CAN_CHANGE),
        (
            "a member of a superuser",
            member_of_a_superuser(&made).await?,
            CAN_CHANGE,
        ),
        (
            "a user that does not exist",
            made.address_of_nobody(),
            "does not exist",
        ),
    ];
    let members = members_of_strong_roles(&made).await?;
    wrong.extend(
        members
            .into_iter()
            .map(|(role, user)| (role, user, CAN_CHANGE)),
    );
    // Only the schema `public` of a new database, because the check comes before the first migration.
    let empty = all_rights(&made.superuser).await?;
    assert_eq!(empty.len(), 1, "{empty:?}");
    for (case, server_user, problem) in &wrong {
        assert_migrate_refuses(&made, server_user, case, problem).await?;
        assert_eq!(all_rights(&made.superuser).await?, empty, "{case}");
    }

    // An administrator can own the database, so that only the name of the user of `migrate` tells the mistake.
    let (name, owner) = (&made.name, made.owner());
    for statement in [
        format!("ALTER DATABASE {name} OWNER TO CURRENT_USER"),
        format!("GRANT CREATE ON DATABASE {name} TO {owner}"),
        format!("GRANT CREATE ON SCHEMA public TO {owner}"),
    ] {
        run(&made.superuser, statement).await?;
    }
    let empty = all_rights(&made.superuser).await?;
    for (case, server_user, problem) in &wrong[..4] {
        assert_migrate_refuses(&made, server_user, case, problem).await?;
        assert_eq!(all_rights(&made.superuser).await?, empty, "{case}");
    }
    let back = format!("ALTER DATABASE {name} OWNER TO {owner}");
    run(&made.superuser, back).await?;

    // The same mistake in the Secret at an upgrade: no right changes.
    ended_well(&made.migrate().await?)?;
    let installed = all_rights(&made.superuser).await?;
    assert!(installed.len() > empty.len(), "{installed:?}");
    for (case, server_user, problem) in &wrong {
        assert_migrate_refuses(&made, server_user, case, problem).await?;
        assert_eq!(all_rights(&made.superuser).await?, installed, "{case}");
    }

    // `serve` refuses the user of each object below too, so `migrate` must stop before the server is away for nothing.
    for object in OBJECTS {
        let object = object.replace("{database}", &made.name);
        let (owner, server_user) = (made.owner(), made.server_user());
        let to_the_server = format!("ALTER {object} OWNER TO {server_user}");
        run(&made.superuser, to_the_server).await?;
        assert_migrate_refuses(&made, &made.server_url, &object, CAN_CHANGE).await?;
        run(&made.superuser, format!("ALTER {object} OWNER TO {owner}")).await?;
    }
    made.remove().await
}
