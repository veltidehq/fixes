//! AC3: Test is one Chat Completions request with a tool, and its answer is a pass or one fixed reason.

use serde_json::{Value, json};

use super::endpoint::{self, Behaviour, ENDPOINT_TEXT, Endpoint, Received, tool_call};
use super::{
    CREDENTIALS, KEY, LATER_KEY, MODEL, assert_no_secret, connection, key_and_bytes, outcome,
    passed, save, test,
};
use crate::people_access::{end, signed_in};
use crate::running_fixes::encryption_key;
use crate::{ADA, TestResult, install};

/// The body of the one request that the endpoint got, and the request.
fn one_request(endpoint: &Endpoint, case: &str) -> TestResult<(Value, Received)> {
    let received = endpoint.take_received();
    let [request] = &received[..] else {
        return Err(format!("{case}: {} requests and not one", received.len()).into());
    };
    Ok((serde_json::from_str(&request.body)?, request.clone()))
}

#[tokio::test]
async fn container_a_test_is_one_request_with_the_key_the_exact_model_and_one_tool() -> TestResult {
    let install = install("model_test_pass", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();

    // Before a save, with the values of the fields. Fixes removes the spaces and the `/` at the end.
    let with_spaces = format!(" {address}/ ");
    let tested = test(&mut ada, &with_spaces, &format!("  {MODEL} "), Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, passed(), "{tested:?}");
    assert_eq!(tested.header("cache-control"), Some("no-store"));
    let (asked, request) = one_request(&endpoint, "before a save")?;
    assert_eq!(
        (&*request.method, &*request.path),
        ("POST", "/v1/chat/completions")
    );
    assert_eq!(request.authorization, Some(format!("Bearer {KEY}")));
    let content_type = request.content_type.unwrap_or_default();
    assert!(
        content_type.starts_with("application/json"),
        "{content_type}"
    );

    assert_eq!(asked["model"], MODEL, "the exact name");
    let tools = asked["tools"].as_array().ok_or("no tools")?;
    let [tool] = &tools[..] else {
        return Err(format!("not one tool: {tools:?}").into());
    };
    assert_eq!(tool["type"], "function");
    let tool_name = tool["function"]["name"].as_str().ok_or("no tool name")?;
    assert!(!tool_name.is_empty());
    assert!(tool["function"]["parameters"].is_object(), "{tool}");
    let messages = asked["messages"].as_array().ok_or("no messages")?;
    assert!(!messages.is_empty());
    // A Run asks in the same way: no forced tool, and no limit that some models refuse.
    for absent in ["tool_choice", "max_tokens", "max_completion_tokens"] {
        assert!(asked.get(absent).is_none(), "the request has {absent}");
    }
    assert_ne!(
        asked.get("stream"),
        Some(&json!(true)),
        "one complete answer"
    );

    // A fixed text and no data of the install.
    let text = request.body;
    let own_port = install.fixes.url.rsplit(':').next().unwrap_or_default();
    for of_the_install in [
        &*ada_id,
        "Ada",
        "Lovelace",
        "example.com",
        own_port,
        install.provider.issuer(),
        &address,
    ] {
        assert!(
            !text.contains(of_the_install),
            "the request has {of_the_install}"
        );
    }
    let again = test(&mut ada, &address, "another-model", Some(KEY)).await?;
    assert_eq!(outcome(&again)?.0, passed());
    let (asked_again, _) = one_request(&endpoint, "another model")?;
    assert_eq!(asked_again["model"], "another-model");
    assert_eq!(asked_again["messages"], asked["messages"]);
    assert_eq!(asked_again["tools"], asked["tools"]);

    // A test saves nothing.
    assert_eq!(connection(&mut ada).await?, Value::Null);
    assert_eq!(install.fixes.number(CREDENTIALS).await?, 0);

    // After a save, a test without a key sends the saved one, and a key in the field goes before it.
    let saved = save(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(saved.status, 200, "{saved:?}");
    for (key, sent) in [(None, KEY), (Some(LATER_KEY), LATER_KEY), (None, KEY)] {
        let tested = test(&mut ada, &address, MODEL, key).await?;
        assert_eq!(outcome(&tested)?.0, passed());
        let (_, request) = one_request(&endpoint, "after a save")?;
        assert_eq!(request.authorization, Some(format!("Bearer {sent}")));
    }

    // Only the first choice counts, and it must call the tool of the request.
    let quiet = json!({"role": "assistant", "content": "I am ready."});
    let call = tool_call(&json!(tool_name), r#"{"ready": true}"#);
    let second_choice = json!({"choices": [
        {"index": 0, "message": quiet, "finish_reason": "stop"},
        {"index": 1, "message": call, "finish_reason": "tool_calls"},
    ]});
    endpoint.set(Behaviour::Body(second_choice.to_string()));
    let tested = test(&mut ada, &address, MODEL, None).await?;
    let expected = (Some("no_tool_call".to_owned()), Some(200));
    assert_eq!(outcome(&tested)?, expected);
    end(install, &[&ada], &[ADA]).await
}

/// A failure with an answer of the endpoint: what the endpoint does, the reason and the status.
fn failures() -> Vec<(&'static str, Behaviour, &'static str, u64)> {
    let words = json!({"role": "assistant", "content": format!("Ready. {ENDPOINT_TEXT}")});
    let other_tool = tool_call(&json!("another_tool"), r#"{"ready": true}"#);
    let page = format!("<html><body>{ENDPOINT_TEXT}</body></html>");
    let other_data = json!({"object": "list", "data": [{"id": ENDPOINT_TEXT}]});
    // More than 1 MB, in an answer that is a good chat completion in all other ways.
    let padding = "a".repeat(1_100_000);
    let too_large = json!({"padding": padding, "choices": [{"index": 0, "message": other_tool}]});
    vec![
        ("401", Behaviour::Status(401), "key_refused", 401),
        ("403", Behaviour::Status(403), "key_refused", 403),
        ("404", Behaviour::Status(404), "not_found", 404),
        ("429", Behaviour::Status(429), "too_many_requests", 429),
        ("400", Behaviour::Status(400), "request_refused", 400),
        ("422", Behaviour::Status(422), "request_refused", 422),
        ("500", Behaviour::Status(500), "endpoint_failed", 500),
        ("503", Behaviour::Status(503), "endpoint_failed", 503),
        ("a page", Behaviour::Body(page), "answer_not_readable", 200),
        (
            "other JSON",
            Behaviour::Body(other_data.to_string()),
            "answer_not_readable",
            200,
        ),
        (
            "half an answer",
            Behaviour::Body(r#"{"choices": [{"index": 0, "mess"#.to_owned()),
            "answer_not_readable",
            200,
        ),
        (
            "too large",
            Behaviour::Body(too_large.to_string()),
            "answer_not_readable",
            200,
        ),
        ("only words", Behaviour::Message(words), "no_tool_call", 200),
        (
            "another tool",
            Behaviour::Message(other_tool),
            "no_tool_call",
            200,
        ),
    ]
}

#[tokio::test]
async fn container_each_failure_of_a_test_has_its_reason_and_no_text_of_the_endpoint() -> TestResult
{
    let install = install("model_test_reasons", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let endpoint = Endpoint::start(Behaviour::CallsTheTool).await?;
    let address = endpoint.address();
    let mut said = Vec::new();

    let cases = failures();
    assert_eq!(cases.len(), 14);
    for (case, behaviour, reason, status) in cases {
        endpoint.set(behaviour);
        let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
        let expected = (Some(reason.to_owned()), Some(status));
        assert_eq!(outcome(&tested)?, expected, "{case}");
        // No repeat, also after a 429 or a 503.
        let (_, request) = one_request(&endpoint, case)?;
        assert_eq!(
            request.authorization,
            Some(format!("Bearer {KEY}")),
            "{case}"
        );
        said.push(tested.body);
    }

    // The tool of the request with arguments that are no JSON object is no pass.
    for arguments in ["[true]", "ready", "\"ready\"", ""] {
        endpoint.set(Behaviour::CallsTheToolWith(arguments));
        let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
        let (reason, status) = outcome(&tested)?;
        let reason = reason.unwrap_or_default();
        let is_named = ["no_tool_call", "answer_not_readable"].contains(&&*reason);
        assert!(is_named, "{arguments:?}: {reason:?}");
        assert_eq!(status, Some(200), "{arguments:?}");
        one_request(&endpoint, arguments)?;
        said.push(tested.body);
    }

    // The same test passes with a good answer, so the answer was the cause of each reason above.
    endpoint.set(Behaviour::CallsTheTool);
    let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
    assert_eq!(outcome(&tested)?.0, passed());
    one_request(&endpoint, "a good answer")?;

    // No answer at all. These have no HTTP status.
    let (other_protocol, connections) = endpoint::not_http().await?;
    for (case, address, reason) in [
        (
            "nobody listens",
            endpoint::closed_address()?,
            "no_connection",
        ),
        ("no HTTP", other_protocol, "no_connection"),
        (
            "an unknown name",
            "https://model.invalid/v1".to_owned(),
            "no_connection",
        ),
        (
            "no TLS at the port",
            endpoint.address_with_tls(),
            "certificate_or_tls",
        ),
    ] {
        let tested = test(&mut ada, &address, MODEL, Some(KEY)).await?;
        let expected = (Some(reason.to_owned()), None);
        assert_eq!(outcome(&tested)?, expected, "{case}");
        said.push(tested.body);
    }
    assert_eq!(endpoint::connections(&connections), 1, "no second try");
    assert!(endpoint.take_received().is_empty(), "a request without TLS");

    let [setting, bytes] = key_and_bytes(&encryption_key())?;
    let secrets = [KEY, ENDPOINT_TEXT, &setting, &bytes];
    assert_no_secret(&said, &secrets, "the answer");
    assert_eq!(
        connection(&mut ada).await?,
        Value::Null,
        "a test saves nothing"
    );
    end(install, &[&ada], &[ADA]).await
}
