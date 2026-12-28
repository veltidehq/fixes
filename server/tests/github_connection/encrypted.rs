//! After a connection, no table and no answer has a credential of the App. Fixes opens the key only for its own use.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::github::{CONVERSION, GitHub};
use super::{APP_ROWS, CREDENTIAL_ROWS, ORGANISATION, REGISTRATION_ROWS, SETTINGS};
use super::{
    assert_no_secret_of, confirm, connect, connection, end, fields, form_address, result, returned,
    send_return, start, started, test, tested,
};
use crate::model_settings::all_rows;
use crate::people_access::{GRACE, change_role, refusal, signed_in};
use crate::running_fixes::{encryption_key, other_encryption_key};
use crate::{ADA, Install, TestResult, install};

/// The action, the person and the changed person of each entry, in the order of the actions.
async fn entries(install: &Install) -> TestResult<Vec<(String, String, Option<String>)>> {
    let entries = "SELECT action, person_name, subject_name FROM access.audit_entries
         WHERE action LIKE 'github%' ORDER BY action";
    Ok(sqlx::query_as(entries)
        .fetch_all(&install.fixes.database)
        .await?)
}

/// Opens a saved credential in the way of Fixes, which opens the webhook secret only from Story 2.8 on.
async fn opened(install: &Install, credential: &str, address: &str) -> TestResult<String> {
    let value = "SELECT encrypted_value FROM secrets.credentials WHERE name = $1";
    let sealed: Vec<u8> = sqlx::query_scalar(value)
        .bind(credential)
        .fetch_one(&install.fixes.database)
        .await?;
    let (nonce, encrypted) = sealed.split_at_checked(NONCE_LEN).ok_or("no nonce")?;
    let key = RandomizedNonceKey::new(&AES_256_GCM, &STANDARD.decode(encryption_key())?)?;
    let place = Aad::from(format!("{credential}\n{address}"));
    let nonce = Nonce::try_assume_unique_for_key(nonce)?;
    let mut value = encrypted.to_vec();
    Ok(String::from_utf8(
        key.open_in_place(nonce, place, &mut value)?.to_vec(),
    )?)
}

/// The stand-in must have made only one App.
async fn assert_has_webhook_secret_of(install: &Install, github: &GitHub) -> TestResult {
    let secrets = github.secrets().into_iter();
    let of_github: Vec<_> = secrets.filter(|one| one.starts_with("webhook-")).collect();
    let saved = opened(install, "github_webhook_secret", &github.address()).await?;
    // Without the values, because CodeQL refuses a secret in the output of a test too.
    assert!(of_github == [saved], "Fixes saved another secret");
    Ok(())
}

#[tokio::test]
async fn container_a_return_saves_the_app_and_only_encrypted_credentials() -> TestResult {
    let install = install("github_encrypted", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let names = ["acme/billing".to_owned()];
    github.install("acme", false, &names);
    assert_eq!(connection(&mut ada).await?, Value::Null);

    let returned = returned(&mut ada, &github).await?;
    assert_eq!(install.fixes.number(REGISTRATION_ROWS).await?, 1);
    let saved = send_return(&mut ada, &returned).await?;
    let (reason, connected) = result(&saved)?;
    assert_eq!(reason, None, "{saved:?}");
    assert_eq!(saved.header("cache-control"), Some("no-store"));
    let name = format!("Fixes {ORGANISATION}");
    let at = connected["connected_at"].as_str().ok_or("no time")?;
    assert!(at.ends_with('Z') && at.len() == 27, "{at}");
    let page = format!("{}/github-apps/fixes-acme-corp-4101", github.address());
    let expected = json!({
        "address": github.address(),
        "app_name": name,
        "app_url": page,
        "owner": ORGANISATION,
        "connected_at": at,
        "connected_by": "Ada Lovelace",
        "is_key_usable": true,
    });
    assert_eq!(connected, expected);

    // One exchange, and it has no credential of Fixes in a header.
    let exchanges = github.received();
    let [exchange] = &exchanges[..] else {
        return Err(format!("not one request: {exchanges:?}").into());
    };
    assert_eq!(exchange.operation, CONVERSION);
    let path = format!("/app-manifests/{}/conversions", returned.code);
    assert_eq!(exchange.path, path);
    assert!(!exchange.headers.contains_key("authorization"));

    assert_eq!(install.fixes.number(APP_ROWS).await?, 1);
    assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 2);
    assert_eq!(install.fixes.number(REGISTRATION_ROWS).await?, 0);
    let by_ada = |action: &str| (action.to_owned(), "Ada Lovelace".to_owned(), None);
    let expected = [
        by_ada("github_app_connected"),
        by_ada("github_private_key_saved"),
        by_ada("github_webhook_secret_saved"),
    ];
    assert_eq!(entries(&install).await?, expected);

    assert_has_webhook_secret_of(&install, &github).await?;

    // The key opens: GitHub takes the signature of the test.
    let settings = ada.get(SETTINGS).await?;
    assert_eq!(settings.json()?["connection"], connected);
    assert_eq!(settings.header("cache-control"), Some("no-store"));
    let test = test(&mut ada).await?;
    assert_eq!(tested(&test)?["reason"], Value::Null, "{test:?}");
    let answers = [saved.body, settings.body, test.body];
    assert_no_secret_of(&github, &answers, "the answer");
    let tables = all_rows(&install).await?;
    let names: Vec<_> = tables.iter().map(|(name, _)| name.as_str()).collect();
    for expected in ["github.app", "github.registrations", "secrets.credentials"] {
        assert!(names.contains(&expected), "{expected} is not in {names:?}");
    }
    let rows: Vec<_> = tables.into_iter().map(|(_, rows)| rows).collect();
    assert_no_secret_of(&github, &rows, "the table");
    end(install, &github, &[&ada], &[ADA]).await
}

/// Fixes cannot use the key: it says so, and it asks GitHub for nothing.
async fn assert_not_usable(
    ada: &mut crate::running_fixes::Browser,
    github: &GitHub,
    case: &str,
) -> TestResult {
    let before = github.received().len();
    assert_eq!(connection(ada).await?["is_key_usable"], false, "{case}");
    let refused = test(ada).await?;
    let expected = (400, "not_connected".to_owned());
    assert_eq!(refusal(&refused), expected, "{case}");
    assert_eq!(github.received().len(), before, "{case}");
    Ok(())
}

#[tokio::test]
async fn container_a_moved_private_key_does_not_open() -> TestResult {
    let install = install("github_moved_key", "ada@example.com").await?;
    let database = &install.fixes.database;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let other = GitHub::start().await?;
    let refused = test(&mut ada).await?;
    assert_eq!(refusal(&refused), (400, "not_connected".to_owned()));
    connect(&mut ada, &github).await?;

    // The value of each credential in the place of the other one.
    let swap = "UPDATE secrets.credentials AS one SET encrypted_value = other.encrypted_value
         FROM secrets.credentials AS other WHERE other.name <> one.name";
    for is_usable in [false, true] {
        let swapped = sqlx::query(swap).execute(database).await?;
        assert_eq!(swapped.rows_affected(), 2);
        if is_usable {
            assert_eq!(connection(&mut ada).await?["is_key_usable"], true);
        } else {
            assert_not_usable(&mut ada, &github, "another use").await?;
        }
    }

    // Another address in each place where the database has it.
    for table in [
        "UPDATE secrets.credentials SET address = $1",
        "UPDATE github.app SET address = $1",
    ] {
        let moved = sqlx::query(table).bind(other.address());
        assert!(moved.execute(database).await?.rows_affected() > 0);
    }
    assert_not_usable(&mut ada, &github, "another address").await?;
    assert!(other.received().is_empty(), "a signature went out");
    end(install, &github, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_after_a_new_encryption_key_a_new_app_replaces_the_old_one() -> TestResult {
    let mut install = install("github_new_key", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    let first = connect(&mut ada, &github).await?;
    let new_key = other_encryption_key();
    install
        .fixes
        .start_again_with_encryption_key(&new_key)
        .await?;
    assert_not_usable(&mut ada, &github, "another encryption key").await?;
    // All other facts stay, so the Admin sees which App to delete.
    let mut expected = first.clone();
    expected["is_key_usable"] = json!(false);
    assert_eq!(connection(&mut ada).await?, expected);

    let second = connect(&mut ada, &github).await?;
    assert_ne!(second["app_url"], first["app_url"]);
    assert_eq!(second["is_key_usable"], true);
    assert_eq!(connection(&mut ada).await?, second);
    assert_eq!(fields(&second).len(), 7);
    assert_eq!(install.fixes.number(APP_ROWS).await?, 1);
    assert_eq!(install.fixes.number(CREDENTIAL_ROWS).await?, 2);
    assert_eq!(entries(&install).await?.len(), 6);
    // GitHub now knows only the second App, so only its key can sign.
    let test = test(&mut ada).await?;
    assert_eq!(tested(&test)?["reason"], Value::Null, "{test:?}");
    end(install, &github, &[&ada], &[ADA]).await
}

/// Another Admin, another GitHub server and another organisation: no fact of the old App stays.
#[tokio::test]
async fn container_a_new_app_replaces_each_fact_of_the_old_one() -> TestResult {
    let install = install("github_replaced", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, grace_id) = signed_in(&install, GRACE).await?;
    let given = change_role(&mut ada, &grace_id, true).await?;
    assert_eq!(given.status, 200, "{given:?}");
    let old = GitHub::start().await?;
    let new = GitHub::start().await?;
    let first = connect(&mut ada, &old).await?;
    let before = old.received().len();

    // Ada waits for GitHub in the meantime. The return of Grace does not end that.
    let of_ada = started(&mut ada, &old.address()).await?;
    let started = start(&mut grace, &new.address(), Some("other-corp")).await?;
    let returned = confirm(&mut grace, &new, &form_address(&started)?).await?;
    let (reason, second) = result(&send_return(&mut grace, &returned).await?)?;
    assert_eq!(reason, None);
    let at = second["connected_at"].as_str().ok_or("no time")?;
    assert!(Some(at) > first["connected_at"].as_str(), "{at}");
    let app_url = second["app_url"].as_str().ok_or("no page")?;
    assert!(app_url.starts_with(&new.address()), "{app_url}");
    let expected = json!({
        "address": new.address(),
        "app_name": "Fixes other-corp",
        "app_url": app_url,
        "owner": "other-corp",
        "connected_at": at,
        "connected_by": "Grace Hopper",
        "is_key_usable": true,
    });
    assert_eq!(second, expected);
    assert_eq!(connection(&mut ada).await?, expected);
    assert_eq!(ada.get(&of_ada).await?.status, 200);

    let test = test(&mut ada).await?;
    assert_eq!(tested(&test)?["reason"], Value::Null, "{test:?}");
    assert_eq!(old.received().len(), before, "a request to the old server");
    assert_has_webhook_secret_of(&install, &new).await?;
    end(install, &new, &[&ada, &grace], &[ADA, GRACE]).await
}
