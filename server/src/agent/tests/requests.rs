//! What goes out: one request with the key, and nothing to the address of a redirect.

use super::endpoint::{Endpoint, answer};
use super::reasons::completion;
use super::*;

#[tokio::test]
async fn a_test_is_one_request_with_the_key_the_exact_model_and_one_tool() {
    let good = completion("report_ready", &json!(r#"{"ready": true}"#));
    let endpoint = Endpoint::start(answer(200, "", &good.to_string())).await;
    let passed = ModelTest {
        reason: None,
        status: Some(200),
    };
    assert_eq!(test(&endpoint.address()).await, passed);

    let received = endpoint.received();
    let [request] = &received[..] else {
        panic!("{} requests and not one", received.len());
    };
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let headers: Vec<_> = head.lines().skip(1).map(str::to_ascii_lowercase).collect();
    for expected in [
        &format!("authorization: bearer {KEY}"),
        "content-type: application/json",
    ] {
        let same = headers.iter().filter(|header| *header == expected);
        assert_eq!(same.count(), 1, "one header of each kind");
    }
    // Some endpoints know the word only with this capital letter.
    let authorization = format!("Bearer {KEY}");
    assert!(head.lines().any(|line| line.ends_with(&authorization)));
    // The whole body, so that a forced tool, a limit of tokens or data of the install cannot come in.
    let expected = json!({
        "model": MODEL,
        "messages": [{
            "role": "user",
            "content": "This is a connection test. Call the tool report_ready with ready set to true.",
        }],
        "tools": [{"type": "function", "function": {
            "name": "report_ready",
            "description": "Reports that the connection works.",
            "parameters": {
                "type": "object",
                "properties": {"ready": {"type": "boolean"}},
                "required": ["ready"],
            },
        }}],
    });
    assert_eq!(serde_json::from_str::<Value>(body).unwrap(), expected);
}

#[tokio::test]
async fn a_redirect_gets_no_request_and_no_key() {
    let good = completion("report_ready", &json!("{}"));
    let other = Endpoint::start(answer(200, "", &good.to_string())).await;
    let elsewhere = format!("{}/chat/completions", other.address());
    for status in [301, 302, 303, 307, 308] {
        for target in [&*elsewhere, "/v1/chat/completions", "/v2"] {
            let location = format!("Location: {target}\r\n");
            let first = Endpoint::start(answer(status, &location, "")).await;
            let expected = failed(Reason::Redirect, Some(status));
            assert_eq!(test(&first.address()).await, expected, "{target}");
            assert_eq!(first.received().len(), 1, "{status} to {target}");
            assert_eq!(other.received().len(), 0, "{status} to {target}");
        }
    }
    // The other endpoint works, so the redirect was the cause.
    assert_eq!(test(&other.address()).await.reason, None);
    assert_eq!(other.received().len(), 1);
}
