//! No log line of any level has the model key, the encryption key or a text of the endpoint.

use std::cell::RefCell;

use serde_json::json;

use super::endpoint::{Behaviour, ENDPOINT_TEXT, Endpoint};
use super::{
    KEY, LATER_KEY, MODEL, SETTINGS, TESTS, assert_no_secret, change, connection, key_and_bytes,
    save, test,
};
use crate::identity_provider::{CLIENT_ID, CLIENT_SECRET, Provider};
use crate::people_access::{refusal, signed_in};
use crate::running_fixes::{Fixes, SignIn, encryption_key};
use crate::{ADA, Install, TestResult};

#[tokio::test]
async fn container_no_log_line_of_any_level_has_the_key() -> TestResult {
    let provider = Provider::start().await?;
    let sign_in = SignIn {
        issuer: provider.issuer(),
        client_id: CLIENT_ID,
        client_secret: CLIENT_SECRET,
        first_admin: "ada@example.com",
    };
    // Each level of each library, because a library can log the headers of a request.
    let fixes = Fixes::start_with_log("model_log", Some(&sign_in), "trace").await?;
    let install = Install {
        provider,
        fixes,
        cookie_values: RefCell::default(),
    };
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let other = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();

    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(connection(&mut ada).await?["model"], MODEL);
    // Each answer of an endpoint that Fixes must not copy: with the key, with a text, to another address.
    let words = json!({"role": "assistant", "content": format!("Ready. {ENDPOINT_TEXT}")});
    let elsewhere = format!("{}/chat/completions", other.address());
    let mut requests = 0;
    for behaviour in [
        Behaviour::CallsTheTool,
        Behaviour::Status(401),
        Behaviour::Status(500),
        Behaviour::Redirect(307, elsewhere),
        Behaviour::Message(words),
        Behaviour::Body(format!("<html>{ENDPOINT_TEXT}</html>")),
    ] {
        endpoint.set(behaviour);
        for key in [None, Some(LATER_KEY)] {
            let tested = test(&mut ada, &address, MODEL, key).await?;
            assert_eq!(tested.status, 200, "{tested:?}");
            requests += 1;
        }
    }
    assert_eq!(
        endpoint.take_received().len(),
        requests,
        "the endpoint got each test"
    );

    // Each refusal of a request that has the key.
    let with_line_break = change(&address, MODEL, Some(&format!("{KEY}\r\nX-Other: 1")));
    let whole = change(&address, MODEL, Some(KEY));
    let in_the_address = format!("https://name:{KEY}@model.example/v1");
    let bodies = [
        json!(KEY).to_string(),
        json!({"address": address, "model": MODEL, "api_key": KEY}).to_string(),
        with_line_break,
        // Half a body that still holds the key: without only its last sign.
        whole[..whole.len() - 1].to_owned(),
    ];
    for body in &bodies {
        for (method, path) in [("PUT", SETTINGS), ("POST", TESTS)] {
            let refused = ada.send_json(method, path, body).await?;
            assert_eq!(refusal(&refused), (400, "invalid_request".to_owned()));
        }
    }
    let refused = save(&mut ada, &in_the_address, MODEL, Some(KEY)).await?;
    assert_eq!(refusal(&refused), (400, "address_not_permitted".to_owned()));
    let replaced = save(&mut ada, &other.address(), MODEL, Some(LATER_KEY)).await?;
    assert_eq!(replaced.status, 200, "{replaced:?}");

    let log = install.fixes.stop().await?;
    let has_the_lowest_level = log.contains(r#""level":"TRACE""#);
    assert!(
        has_the_lowest_level,
        "the log has no line of the level trace"
    );
    let [setting, bytes] = key_and_bytes(&encryption_key())?;
    let secrets = [KEY, LATER_KEY, &setting, &bytes, ENDPOINT_TEXT];
    assert_no_secret(&[log], &secrets, "the log");
    Ok(())
}
