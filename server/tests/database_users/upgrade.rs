//! An upgrade: `migrate` runs first, then the server starts, and each row of the install is still there.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::{Connection, PgConnection};

use super::{NO_RIGHT, applied, attempt, is_kept, own_migrations, refusal, rows_of_each_table};
use crate::github_connection::github::GitHub;
use crate::github_connection::{connect, connection, returned, send_return};
use crate::metrics_port::{scrape, with_metrics};
use crate::model_settings::endpoint::{Behaviour, Endpoint};
use crate::model_settings::{KEY, MODEL, outcome, passed, save, test};
use crate::people_access::{GRACE, change_role, end, signed_in};
use crate::project_people::{MAINTAINER, NAME, changed};
use crate::running_fixes::{Database, Fixes};
use crate::{ADA, ME, TestResult, install, projects};

/// Rows of an install of the version before this one, for each table that it had.
/// NOTE: a story with a new migration moves this to the tables of the version before it.
const OLD_ROWS: [&str; 9] = [
    "INSERT INTO access.people (id, issuer, subject, name, email, is_admin)
     VALUES ('018f0000-0000-7000-8000-000000000001', 'https://accounts.example', 'subject-of-ada',
         'Ada Lovelace', 'ada@example.com', true)",
    "INSERT INTO access.sessions (id, person_id, token_hash, expires_at)
     VALUES (gen_random_uuid(), '018f0000-0000-7000-8000-000000000001', sha256('a-secret'),
         now() + interval '12 hours')",
    "INSERT INTO access.audit_entries
         (id, action, person_id, person_name, subject_kind, subject_id, subject_name, subject_email)
     VALUES (gen_random_uuid(), 'role_given', gen_random_uuid(), 'Ada Lovelace',
         'person', gen_random_uuid(), 'Grace Hopper', 'grace@example.com')",
    // A change of the install, which has no object.
    "INSERT INTO access.audit_entries (id, action, person_id, person_name, person_email)
     VALUES (gen_random_uuid(), 'model_changed', gen_random_uuid(), 'Ada Lovelace', 'ada@example.com')",
    "INSERT INTO secrets.credentials (name, address, encrypted_value, saved_by_id, saved_by_name)
     VALUES ('model_key', 'https://models.example/v1', 'not-a-real-value', gen_random_uuid(),
         'Ada Lovelace')",
    "INSERT INTO agent.model_settings (address, model) VALUES ('https://models.example/v1', 'm')",
    "INSERT INTO github.registrations (id, state, address, organisation, person_id)
     VALUES (gen_random_uuid(), 'a-state', 'https://github.com', 'acme', gen_random_uuid())",
    "INSERT INTO github.app (app_id, address, name, url, owner, connected_by_id, connected_by_name)
     VALUES (4101, 'https://github.com', 'Fixes acme', 'https://github.com/apps/fixes-acme', 'acme',
         gen_random_uuid(), 'Ada Lovelace')",
    "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
     VALUES (gen_random_uuid(), 'Billing', 'https://github.com', 7, 'acme/billing')",
];

/// Makes an install of the version before this one with `OLD_ROWS`. Gives its rows too.
async fn old_install(test: &str) -> TestResult<(Database, BTreeMap<String, Vec<Value>>)> {
    let made = Database::create(test).await?;
    let before_last = own_migrations().into_iter().rev().nth(1);
    let before_last = before_last.ok_or("fewer than two migrations")?;
    let mut owner = PgConnection::connect(&made.owner_url).await?;
    sqlx::migrate!().run_to(before_last, &mut owner).await?;
    for row in OLD_ROWS {
        sqlx::query(row).execute(&mut owner).await?;
    }
    owner.close().await?;
    let before = rows_of_each_table(&made.superuser).await?;
    assert!(!before.is_empty(), "the version before has no table");
    for (table, rows) in &before {
        assert!(
            !rows.is_empty(),
            "{table} has no row; give it one in OLD_ROWS"
        );
    }
    Ok((made, before))
}

/// The old entries still say what their object is.
async fn assert_kinds(fixes: &Fixes) -> TestResult {
    let kinds = "SELECT action, subject_kind FROM access.audit_entries ORDER BY action";
    let kinds: Vec<(String, Option<String>)> =
        sqlx::query_as(kinds).fetch_all(&fixes.database).await?;
    let kinds: Vec<_> = kinds
        .iter()
        .map(|(action, kind)| (&**action, kind.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [("model_changed", None), ("role_given", Some("person"))]
    );
    Ok(())
}

async fn assert_keeps(fixes: &Fixes, before: &BTreeMap<String, Vec<Value>>) -> TestResult {
    let after = rows_of_each_table(&fixes.database).await?;
    for (table, rows) in before {
        let kept = after.get(table).ok_or(format!("{table} is away"))?;
        assert_eq!(kept.len(), rows.len(), "{table}");
        for row in rows {
            assert!(is_kept(row, kept), "{table}: {row} is not in {kept:?}");
        }
    }
    assert_kinds(fixes).await?;
    let versions = applied(&fixes.database).await?;
    assert_eq!(versions, own_migrations());
    Ok(())
}

#[tokio::test]
async fn container_an_upgrade_from_the_version_before_keeps_each_row() -> TestResult {
    let (made, before) = old_install("upgrade_one_version").await?;
    let fixes = Fixes::start_on(made, None).await?;
    assert_keeps(&fixes, &before).await?;
    fixes.stop().await?;
    Ok(())
}

/// An install with Compose gives no command, and each of its starts finds the data of the start before.
#[tokio::test]
async fn container_a_start_without_a_command_upgrades_and_starts_again_with_the_same_rows()
-> TestResult {
    let (made, before) = old_install("upgrade_one_user").await?;
    let mut fixes = Fixes::start_with_one_user_on(made).await?;
    assert_keeps(&fixes, &before).await?;
    let mut prometheus = with_metrics(&mut fixes, &[]).await?;
    assert_keeps(&fixes, &before).await?;
    // The metrics port is not only for `serve`.
    scrape(&mut prometheus).await?;
    fixes.stop().await?;
    Ok(())
}

#[tokio::test]
async fn container_an_upgrade_keeps_the_people_the_credentials_and_the_protected_entries()
-> TestResult {
    let mut install = install("upgrade_same_version", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let saved = save(&mut ada, &endpoint.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let github = GitHub::start().await?;
    let connected = connect(&mut ada, &github).await?;
    github.install("acme", false, &["acme/billing".to_owned()]);
    let project = projects::added(&mut ada, "Billing", "acme/billing").await?;
    let project_id = project["id"].as_str().ok_or("no id")?;
    for body in [MAINTAINER, NAME] {
        changed(&mut ada, project_id, &grace_id, body).await?;
    }
    // This one waits for GitHub during the upgrade.
    let waiting = returned(&mut ada, &github).await?;
    let before = rows_of_each_table(&install.fixes.database).await?;
    assert!(before.len() >= 9, "{:?}", before.keys());
    for (table, rows) in &before {
        // NOTE: a story with a new table gives it a row above, so that an upgrade is proven for it.
        assert!(!rows.is_empty(), "{table} has no row in this test");
    }

    install.fixes.upgrade().await?;
    assert_eq!(rows_of_each_table(&install.fixes.database).await?, before);
    let me = ada.get(ME).await?;
    assert_eq!(me.status, 200, "the session of before the upgrade: {me:?}");
    // The key of the model still opens: Fixes sends it, and the request has no key.
    let tested = test(&mut ada, &endpoint.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = endpoint.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {KEY}"))]);

    // The key of the App opens too, and the registration still takes its return.
    assert_eq!(connection(&mut ada).await?, connected);
    let read = ada.get(&projects::path(&project)).await?;
    assert_eq!(read.json()?, project);
    let later = send_return(&mut ada, &waiting).await?;
    assert_eq!(later.json()?["reason"], Value::Null, "{later:?}");

    // The entries are still protected: the server's user has no right, and the trigger refuses the owner.
    let made = &install.fixes.made;
    for statement in [
        "UPDATE access.audit_entries SET person_name = 'Mallory'",
        "DELETE FROM access.audit_entries",
        "TRUNCATE access.audit_entries",
    ] {
        for (user, message) in [
            (&made.server_url, "permission denied"),
            (
                &made.owner_url,
                "an audit entry cannot be changed or deleted",
            ),
        ] {
            let refused = attempt(user, statement).await?;
            let (code, said) = refusal(&refused);
            assert_eq!(code.as_deref(), Some(NO_RIGHT), "{statement}: {said}");
            assert!(said.starts_with(message), "{statement}: {said}");
        }
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
