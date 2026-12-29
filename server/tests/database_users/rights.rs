//! The rights that `migrate` gives to the server's user: the ones that Fixes needs, and none to another user.

use sqlx::{AssertSqlSafe, Connection, PgConnection};

use super::{NO_RIGHT, attempt, refusal, table_rights};
use crate::TestResult;
use crate::running_fixes::{Database, Fixes, ended_well};

/// The rights that `migrate` gives for a table, by the name of the table.
fn expected_rights(table: &str) -> String {
    let rights = match table {
        "access.audit_entries" => "INSERT,SELECT",
        "public._sqlx_migrations" => "SELECT",
        // PostgreSQL makes this schema, so another program can have a table there.
        _ if table.starts_with("public.") => "",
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

    // The text of PostgreSQL also has a right to give the right on, a right on one column, and each other user.
    let of_entries =
        "SELECT relacl::text FROM pg_class WHERE oid = 'access.audit_entries'::regclass
         UNION ALL SELECT format('%s %s', attname, attacl) FROM pg_attribute
         WHERE attrelid = 'access.audit_entries'::regclass AND attacl IS NOT NULL";
    let of_entries: Vec<String> = sqlx::query_scalar(of_entries)
        .fetch_all(&fixes.database)
        .await?;
    let owner = fixes.made.owner();
    // `a` is INSERT and `r` is SELECT.
    let expected = format!("{{{owner}=arwdDxtm/{owner},{user}=ar/{owner}}}");
    assert_eq!(of_entries, [expected]);

    // With one of these, the server's user could give its right to another user.
    let can_give_on = "SELECT oid::regclass::text FROM pg_class
         WHERE relkind = 'r' AND relnamespace::regnamespace::text = ANY($2)
             AND has_table_privilege($1, oid, 'SELECT WITH GRANT OPTION, INSERT WITH GRANT OPTION,
                 UPDATE WITH GRANT OPTION, DELETE WITH GRANT OPTION')";
    let can_give_on: Vec<String> = sqlx::query_scalar(can_give_on)
        .bind(&user)
        .bind(schemas)
        .fetch_all(&fixes.database)
        .await?;
    assert_eq!(can_give_on, [""; 0]);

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
        "access.project_roles",
        "access.sessions",
        "agent.model_settings",
        "projects.projects",
        "public._sqlx_migrations",
        "secrets.credentials",
    ];
    let schemas = ["access", "agent", "projects", "public", "secrets"];
    assert_rights(&fixes, &tables, &schemas).await?;
    let no_new_schema = "SELECT has_database_privilege($1, current_database(), 'CREATE')";
    let can_create: bool = sqlx::query_scalar(no_new_schema)
        .bind(made.server_user())
        .fetch_one(&fixes.database)
        .await?;
    assert!(!can_create, "the server's user can make a schema");

    // A later version makes a table, a schema and a sequence. Somebody gave rights by hand, and made the owner of the
    // tables the owner of `public` too, where another program has a table.
    let mut owner = PgConnection::connect(&made.owner_url).await?;
    let server_user = made.server_user();
    for statement in [
        "CREATE TABLE access.later (word text)".to_owned(),
        "CREATE SCHEMA later_module".to_owned(),
        "CREATE TABLE later_module.things (id serial PRIMARY KEY, word text)".to_owned(),
        format!(
            "GRANT UPDATE, DELETE, TRUNCATE ON access.audit_entries TO {server_user} WITH GRANT OPTION"
        ),
        format!("GRANT INSERT, UPDATE, DELETE ON _sqlx_migrations TO {server_user}"),
        format!("ALTER SCHEMA public OWNER TO {}", made.owner()),
        "CREATE TABLE public.of_another_program (word text)".to_owned(),
    ] {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&mut owner)
            .await?;
    }
    owner.close().await?;
    // The server's user gave such a right to everybody, and PostgreSQL does not take it back by itself.
    let mut server = PgConnection::connect(&made.server_url).await?;
    sqlx::query("GRANT UPDATE ON access.audit_entries TO PUBLIC")
        .execute(&mut server)
        .await?;
    server.close().await?;
    let before = table_rights(&fixes.database, &server_user).await?;
    for expected in [
        "access.audit_entries: DELETE,INSERT,SELECT,TRUNCATE,UPDATE",
        "access.later: ",
        "later_module.things: ",
        "public._sqlx_migrations: DELETE,INSERT,SELECT,UPDATE",
    ] {
        assert!(before.iter().any(|one| one == expected), "{before:?}");
    }

    // The rights come again with each run, while the server runs. `migrate` reads only the name of the user from the
    // second address: nothing answers there, and the password is wrong.
    let only_the_name = format!("postgres://{server_user}:wrong@127.0.0.1:1/away");
    ended_well(&made.migrate_as(&made.owner_url, &only_the_name).await?)?;
    let later = [
        "access.later",
        "later_module.things",
        "public.of_another_program",
    ];
    let tables = [&tables[..], &later].concat();
    let schemas = ["access", "agent", "later_module", "public", "secrets"];
    assert_rights(&fixes, &tables, &schemas).await?;
    // The number of a row comes from a sequence, which has rights of its own.
    let add = "INSERT INTO later_module.things (word) VALUES ('a')";
    attempt(&made.server_url, add).await??;
    let set_back = "SELECT setval('later_module.things_id_seq', 1)";
    attempt(&made.owner_url, set_back).await??;
    let refused = attempt(&made.server_url, set_back).await?;
    let (code, message) = refusal(&refused);
    assert_eq!(code.as_deref(), Some(NO_RIGHT), "{message}");
    assert_a_stranger_has_no_right(&fixes).await?;
    fixes.stop().await?;
    Ok(())
}

/// Another user of the same PostgreSQL has only what PostgreSQL gives to everybody.
async fn assert_a_stranger_has_no_right(fixes: &Fixes) -> TestResult {
    fixes.made.add_user("stranger").await?;
    let stranger = format!("{}_stranger", fixes.made.name);
    let rights = table_rights(&fixes.database, &stranger).await?;
    assert!(rights.len() >= 6, "{rights:?}");
    assert!(rights.iter().all(|one| one.ends_with(": ")), "{rights:?}");
    let schemas = "SELECT nspname::text FROM pg_namespace
         WHERE nspname !~ '^pg_' AND nspname NOT IN ('information_schema', 'public')
             AND has_schema_privilege($1, oid, 'USAGE, CREATE')";
    let schemas: Vec<String> = sqlx::query_scalar(schemas)
        .bind(&stranger)
        .fetch_all(&fixes.database)
        .await?;
    assert!(schemas.is_empty(), "{schemas:?}");
    Ok(())
}

/// An administrator can choose a name that SQL accepts only in quotes.
#[tokio::test]
async fn container_migrate_gives_the_rights_to_a_user_whose_name_needs_quotes() -> TestResult {
    let made = Database::create("quoted_user").await?;
    let address = made.add_user("Second-User").await?;
    ended_well(&made.migrate_as(&made.owner_url, &address).await?)?;
    let user = format!("{}_Second-User", made.name);
    let rights = table_rights(&made.superuser, &user).await?;
    let people = expected_rights("access.people");
    assert!(rights.contains(&people), "{rights:?}");
    made.remove().await
}

/// With a superuser as the owner, `migrate` must not take the schemas of PostgreSQL, or of another owner, for schemas of Fixes.
#[tokio::test]
async fn container_a_superuser_as_the_owner_gives_no_right_on_postgresql_itself() -> TestResult {
    let made = Database::create("superuser_as_owner").await?;
    let mut another_owner = PgConnection::connect(&made.owner_url).await?;
    for statement in [
        "CREATE SCHEMA of_another_owner",
        "CREATE TABLE of_another_owner.things (word text)",
    ] {
        sqlx::query(statement).execute(&mut another_owner).await?;
    }
    another_owner.close().await?;
    ended_well(
        &made
            .migrate_as(&made.superuser_url, &made.server_url)
            .await?,
    )?;
    let rights = table_rights(&made.superuser, &made.server_user()).await?;
    let people = expected_rights("access.people");
    assert!(rights.contains(&people), "{rights:?}");
    let of_another_owner = "of_another_owner.things: ".to_owned();
    assert!(rights.contains(&of_another_owner), "{rights:?}");

    // PostgreSQL gives some rights to everybody, so these are the ones that a user without any right of Fixes has not.
    let only_of_the_server = "WITH other AS (
             SELECT oid, nspname FROM pg_namespace
             WHERE nspname ~ '^pg_' OR nspname IN ('information_schema', 'of_another_owner'))
         SELECT format('%s %s', class.oid::regclass, one)
         FROM pg_class AS class JOIN other ON other.oid = class.relnamespace,
             unnest(ARRAY['SELECT', 'INSERT', 'UPDATE', 'DELETE', 'TRUNCATE', 'REFERENCES', 'TRIGGER']) AS one
         WHERE class.relkind IN ('r', 'v', 'm', 'p') AND has_table_privilege($1, class.oid, one)
             AND NOT has_table_privilege($2, class.oid, one)
         UNION ALL SELECT format('schema %s %s', nspname, one)
         FROM other, unnest(ARRAY['USAGE', 'CREATE']) AS one
         WHERE has_schema_privilege($1, oid, one) AND NOT has_schema_privilege($2, oid, one)";
    made.add_user("stranger").await?;
    let only_of_the_server: Vec<String> = sqlx::query_scalar(only_of_the_server)
        .bind(made.server_user())
        .bind(format!("{}_stranger", made.name))
        .fetch_all(&made.superuser)
        .await?;
    assert_eq!(only_of_the_server, [""; 0]);

    // The password hashes of each user. A superuser reads them, so the statement is good.
    let hashes = "SELECT rolpassword FROM pg_authid";
    attempt(&made.superuser_url, hashes).await??;
    let refused = attempt(&made.server_url, hashes).await?;
    let (code, message) = refusal(&refused);
    assert_eq!(code.as_deref(), Some(NO_RIGHT), "{message}");
    made.remove().await
}
