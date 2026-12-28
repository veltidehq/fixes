//! The key goes only to the complete address with which it was saved, and never after a redirect.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::endpoint::{Behaviour, Endpoint};
use super::{
    KEY, LATER_KEY, MODEL, assert_no_secret, connection, key_and_bytes, key_needed, outcome,
    passed, save, test,
};
use crate::github_connection::github::GitHub;
use crate::github_connection::{Returned, connect, read_form, send_return, started};
use crate::people_access::{end, refusal, signed_in};
use crate::running_fixes::{encryption_key, other_encryption_key};
use crate::{ADA, TestResult, install};

const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];
/// The warning of `secrets` for a saved value that the encryption key or the address does not open.
const DOES_NOT_OPEN: &str = "a saved credential does not open";

#[tokio::test]
async fn container_a_redirect_gets_no_request_and_no_key() -> TestResult {
    let install = install("model_redirect", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = first.address();
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    let elsewhere = format!("{}/chat/completions", other.address());
    let same = format!("{address}/chat/completions");
    let targets = [&*elsewhere, &*same, "/v2/chat/completions"];
    // With the key of the field, and with the saved one.
    for key in [Some(KEY), None] {
        for status in REDIRECTS {
            for target in targets {
                first.set(Behaviour::Redirect(status, target.to_owned()));
                let tested = test(&mut ada, &address, MODEL, key).await?;
                let expected = (Some("redirect".to_owned()), Some(u64::from(status)));
                assert_eq!(outcome(&tested)?, expected, "{status} to {target}");
                // One request to the address of the Admin, and none to the address of the redirect.
                let received = first.take_received();
                let paths: Vec<_> = received.iter().map(|one| one.path.as_str()).collect();
                assert_eq!(paths, ["/v1/chat/completions"], "{status} to {target}");
                assert!(other.take_received().is_empty(), "{status} to {target}");
            }
        }
    }

    // Without the redirect, the same test passes, so the redirect was the cause.
    first.set(Behaviour::CallsTheTool);
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_saved_key_goes_only_to_the_address_of_its_save() -> TestResult {
    let install = install("model_one_address", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = first.address();

    // Without a saved key, a request without a key has nothing to send.
    let nothing = save(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&nothing), key_needed());
    let nothing = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&nothing), key_needed());

    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;
    let entries = "SELECT count(*) FROM access.audit_entries";
    let entries_before = install.fixes.number(entries).await?;

    // Another host, another path, another name for the same machine, and another port.
    let other_path = address.replace("/v1", "/v2");
    let other_name = address.replace("127.0.0.1", "localhost");
    let below = format!("{address}/more");
    let above = address.replace("/v1", "");
    for new in [&other.address(), &other_path, &other_name, &below, &above] {
        assert_ne!(new, &address);
        let refused = save(&mut ada, new, MODEL, None).await?;
        assert_eq!(refusal(&refused), key_needed(), "save {new}");
        let refused = test(&mut ada, new, MODEL, None).await?;
        assert_eq!(refusal(&refused), key_needed(), "test {new}");
    }
    assert!(first.take_received().is_empty(), "the key went out");
    assert!(other.take_received().is_empty(), "the key went out");
    assert_eq!(connection(&mut ada).await?, before, "nothing is saved");
    assert_eq!(install.fixes.number(entries).await?, entries_before);

    // The same address in the way that Fixes saved it: with spaces and one `/` at its end.
    let tested = test(&mut ada, &format!(" {address}/ "), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = first.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {KEY}"))]);

    // A new address with its key replaces both, and the first address needs the key again.
    let moved = save(&mut ada, &other.address(), MODEL, Some(LATER_KEY)).await?;
    assert_eq!(moved.status, 200, "{moved:?}");
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let tested = test(&mut ada, &other.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    let received = other.take_received();
    let keys: Vec<_> = received
        .iter()
        .map(|one| one.authorization.clone())
        .collect();
    assert_eq!(keys, [Some(format!("Bearer {LATER_KEY}"))]);
    assert!(
        first.take_received().is_empty(),
        "the first address got a key"
    );
    // No key for an address is not a key that does not open.
    assert!(!install.fixes.log_so_far()?.contains(DOES_NOT_OPEN));
    end(install, &[&ada], &[ADA]).await
}

/// Somebody who can write to the database moves the encrypted key to an address of their own.
#[tokio::test]
async fn container_a_key_that_somebody_moved_to_another_address_does_not_open() -> TestResult {
    let install = install("model_moved_key", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let first = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let saved = save(&mut ada, &first.address(), MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");

    let tables = ["secrets.credentials", "agent.model_settings"];
    let move_to = async |address: String| {
        for table in tables {
            let moved = format!("UPDATE {table} SET address = $1");
            let moved = sqlx::query(sqlx::AssertSqlSafe(moved)).bind(&address);
            let moved = moved.execute(&install.fixes.database).await?;
            assert_eq!(moved.rows_affected(), 1, "{table}");
        }
        TestResult::Ok(())
    };
    move_to(other.address()).await?;
    let refused = test(&mut ada, &other.address(), MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let refused = save(&mut ada, &other.address(), "another-model", None).await?;
    assert_eq!(refusal(&refused), key_needed());
    assert!(other.take_received().is_empty(), "the moved key went out");
    assert!(first.take_received().is_empty());

    // Back at its address, the same value opens, so the address was the cause.
    move_to(first.address()).await?;
    let tested = test(&mut ada, &first.address(), MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    assert_eq!(first.take_received().len(), 1);
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_new_encryption_key_needs_the_model_key_again() -> TestResult {
    let mut install = install("model_new_encryption_key", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    let before = connection(&mut ada).await?;

    let (old, new) = (encryption_key(), other_encryption_key());
    install.fixes.start_again_with_encryption_key(&new).await?;
    // Fixes still says who saved the key and when, and that it cannot open the value.
    let mut without_key = before.clone();
    without_key["is_key_usable"] = false.into();
    assert_eq!(connection(&mut ada).await?, without_key);
    // A warning for each look at the panel would raise the count that operators watch.
    assert!(!install.fixes.log_so_far()?.contains(DOES_NOT_OPEN));
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());
    let refused = save(&mut ada, &address, "another-model", None).await?;
    assert_eq!(refusal(&refused), key_needed());
    assert!(endpoint.take_received().is_empty());
    let now = connection(&mut ada).await?;
    assert_eq!(now, without_key, "nothing is saved");

    let again = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(again.status, 200, "{again:?}");
    assert_eq!(again.json()?["connection"]["is_key_usable"], true);
    let tested = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    // With the first encryption key again, the first value does not come back.
    install.fixes.start_again_with_encryption_key(&old).await?;
    let refused = test(&mut ada, &address, MODEL, None).await?;
    assert_eq!(refusal(&refused), key_needed());

    let log = install.fixes.log_so_far()?;
    // The answer is the same as without a saved key, so only the log gives the cause.
    assert!(log.contains(DOES_NOT_OPEN), "the log has no cause");
    let ([old, old_bytes], [new, new_bytes]) = (key_and_bytes(&old)?, key_and_bytes(&new)?);
    let secrets = [KEY, &old, &old_bytes, &new, &new_bytes];
    assert_no_secret(&[log], &secrets, "the log");
    end(install, &[&ada], &[ADA]).await
}

/// A proxy reads each request to an `http` address, also the key. An `https` address gets a tunnel, which it cannot read.
#[tokio::test]
async fn container_an_http_address_uses_no_proxy() -> TestResult {
    let mut install = install("model_no_proxy", "ada@example.com").await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let proxy = Endpoint::start(Behaviour::CallsTheTool).await?;
    let proxy_address = proxy.address().replace("/v1", "");
    let settings = [
        ("HTTP_PROXY", &*proxy_address),
        ("http_proxy", &*proxy_address),
    ];
    install.fixes.start_again_with(&settings).await?;
    // The identity provider and GitHub have an `http` address too.
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    connect(&mut ada, &github).await?;
    let address = endpoint.address().replace("127.0.0.1", "localhost");
    let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    assert_eq!(endpoint.take_received().len(), 1);
    assert!(proxy.take_received().is_empty(), "the proxy got a request");
    end(install, &[&ada], &[ADA]).await
}

/// Notes the first line of each request to a proxy, and ends the connection.
fn proxy_that_notes() -> TestResult<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = noted.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            // In a variable, because the connection must not end, and Fixes must not answer, before the note is there.
            let mut request = BufReader::new(stream);
            let mut line = String::new();
            if request.read_line(&mut line).is_ok()
                && let Ok(mut notes) = notes.lock()
            {
                notes.push(line.trim().to_owned());
            }
        }
    });
    Ok((address, noted))
}

/// The three HTTP clients of Fixes: for the identity provider, for the model endpoint and for GitHub.
#[tokio::test]
async fn container_https_requests_go_through_the_proxy_except_to_the_named_hosts() -> TestResult {
    let mut install = install("https_proxy", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (proxy, noted) = proxy_that_notes()?;
    let take = || -> TestResult<Vec<String>> {
        let mut noted = noted.lock().map_err(|_| "the proxy failed")?;
        Ok(std::mem::take(&mut *noted))
    };
    let settings = [
        ("HTTPS_PROXY", &*proxy),
        ("NO_PROXY", "127.0.0.1"),
        ("FIXES_OIDC_ISSUER", "https://accounts.invalid"),
    ];
    install.fixes.start_again_with(&settings).await?;
    let no_connection = (Some("no_connection".to_owned()), None);
    let model = "https://models.invalid/v1";
    let tested = test(&mut ada, model, MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&tested)?, no_connection);
    assert_eq!(take()?, ["CONNECT models.invalid:443 HTTP/1.1"]);
    install.fixes.browser().get("/sign-in").await?;
    assert_eq!(take()?, ["CONNECT accounts.invalid:443 HTTP/1.1"]);
    let form = started(&mut ada, "https://github.invalid").await?;
    let form = read_form(&ada.get(&form).await?)?;
    let (_, state) = form.action.split_once("?state=").ok_or("no state")?;
    let returned = Returned {
        code: "a-code-of-the-test".to_owned(),
        state: state.to_owned(),
    };
    send_return(&mut ada, &returned).await?;
    assert_eq!(take()?, ["CONNECT github.invalid:443 HTTP/1.1"]);

    // Port 1 of this machine refuses each connection, so a request past the proxy ends at once.
    let past = test(&mut ada, "https://127.0.0.1:1/v1", MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&past)?, no_connection);
    let settings = [("FIXES_OIDC_ISSUER", "https://127.0.0.1:1")];
    install.fixes.start_again_with(&settings).await?;
    install.fixes.browser().get("/sign-in").await?;
    assert!(take()?.is_empty(), "a host in NO_PROXY went to the proxy");
    end(install, &[&ada], &[ADA]).await
}
