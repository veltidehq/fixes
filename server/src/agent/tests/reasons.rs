//! Each failure of a test has its reason, and no log line has the key or a text of the endpoint.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::TcpListener;
use tracing_subscriber::util::SubscriberInitExt;

use super::endpoint::{Endpoint, answer};
use super::*;

const ENDPOINT_TEXT: &str = "internal-text-of-the-endpoint";

/// Keeps each log line of a test.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// Each level of each library, because a library can log the headers of a request.
    fn everything(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        // NOTE: this `set_default` also takes the lines of the crate `log`, as `init` in `main.rs` does.
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish()
            .set_default()
    }

    fn assert_no_secret(&self) {
        let text = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        // The libraries write lines at this level, so the search below can find something.
        assert!(text.contains("TRACE"), "{text}");
        for (position, hidden) in [KEY, ENDPOINT_TEXT].into_iter().enumerate() {
            assert!(!text.contains(hidden), "the log has text {position}");
        }
    }
}

impl Write for Log {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(text);
        Ok(text.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A chat completion whose first choice calls the tool `name`.
pub fn completion(name: &str, arguments: &Value) -> Value {
    json!({"choices": [{"index": 0, "message": {
        "role": "assistant",
        "content": null,
        "tool_calls": [{"id": "1", "type": "function", "function": {"name": name, "arguments": arguments}}],
    }}]})
}

#[tokio::test]
async fn each_status_of_the_endpoint_has_its_reason_after_one_request() {
    let log = Log::default();
    let _guard = log.everything();
    for (status, reason) in [
        (300, Reason::Redirect),
        (304, Reason::Redirect),
        (400, Reason::RequestRefused),
        (401, Reason::KeyRefused),
        (403, Reason::KeyRefused),
        (404, Reason::NotFound),
        (408, Reason::RequestRefused),
        (422, Reason::RequestRefused),
        (429, Reason::TooManyRequests),
        (500, Reason::EndpointFailed),
        (502, Reason::EndpointFailed),
        (503, Reason::EndpointFailed),
    ] {
        let said = format!("Incorrect API key provided: {KEY}. {ENDPOINT_TEXT}");
        let endpoint = Endpoint::start(answer(status, "Retry-After: 0\r\n", &said)).await;
        let expected = failed(reason, Some(status));
        assert_eq!(test(&endpoint.address()).await, expected);
        assert_eq!(endpoint.received().len(), 1, "no repeat after {status}");
    }
    log.assert_no_secret();
}

#[tokio::test]
async fn an_answer_without_the_tool_call_is_no_pass() {
    let log = Log::default();
    let _guard = log.everything();
    let good = completion("report_ready", &json!("{}"));
    let words = json!({"role": "assistant", "content": format!("I am ready. {ENDPOINT_TEXT}")});
    let with_words = json!({"choices": [{"message": words}]});
    let second_choice = json!({"choices": [{"message": words}, good["choices"][0]]});
    let mut second_call = completion("another_tool", &json!("{}"));
    let calls = "/choices/0/message/tool_calls";
    let own_call = good.pointer(calls).unwrap()[0].clone();
    let both = second_call.pointer_mut(calls).unwrap().as_array_mut();
    both.unwrap().push(own_call);
    for (case, body, expected) in [
        ("a call", good, None),
        ("a second call", second_call, None),
        ("only words", with_words, Some(Reason::NoToolCall)),
        ("the second choice", second_choice, Some(Reason::NoToolCall)),
        (
            "another tool",
            completion("another_tool", &json!("{}")),
            Some(Reason::NoToolCall),
        ),
        (
            "a list as the arguments",
            completion("report_ready", &json!("[true]")),
            Some(Reason::NoToolCall),
        ),
        (
            "half an object as the arguments",
            completion("report_ready", &json!(r#"{"ready": tr"#)),
            Some(Reason::NoToolCall),
        ),
        (
            "an object that is no text",
            completion("report_ready", &json!({"ready": true})),
            Some(Reason::NoToolCall),
        ),
        (
            "no choice",
            json!({"choices": []}),
            Some(Reason::AnswerNotReadable),
        ),
        ("a list", json!([1]), Some(Reason::AnswerNotReadable)),
        (
            "a choice without a message",
            json!({"choices": [{"text": ENDPOINT_TEXT}]}),
            Some(Reason::AnswerNotReadable),
        ),
    ] {
        let endpoint = Endpoint::start(answer(200, "", &body.to_string())).await;
        let test = test(&endpoint.address()).await;
        assert_eq!((test.reason, test.status), (expected, Some(200)), "{case}");
    }
    log.assert_no_secret();
}

#[tokio::test]
async fn an_answer_that_ends_early_or_is_too_large_is_not_readable() {
    let good = completion("report_ready", &json!("{}")).to_string();
    let one_megabyte = 1024 * 1024;
    let padded = |size: usize| good.clone() + &" ".repeat(size - good.len());
    let largest = Endpoint::start(answer(200, "", &padded(one_megabyte))).await;
    assert_eq!(test(&largest.address()).await.reason, None);

    let whole = answer(200, "", &good);
    // Without the length, the end of the connection is the end of the answer.
    let without_length = format!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}",
        &good[..40]
    );
    for (case, answer) in [
        ("an early end", whole[..whole.len() - 10].to_owned()),
        ("an early end without a length", without_length),
        ("too large", answer(200, "", &padded(one_megabyte + 1))),
        ("no body", answer(204, "", "")),
        ("a page", answer(200, "", "<html></html>")),
    ] {
        let status = if case == "no body" { 204 } else { 200 };
        let endpoint = Endpoint::start(answer).await;
        let expected = failed(Reason::AnswerNotReadable, Some(status));
        assert_eq!(test(&endpoint.address()).await, expected, "{case}");
        assert_eq!(endpoint.received().len(), 1, "{case}");
    }
}

#[tokio::test]
async fn a_failure_before_an_answer_has_no_status() {
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        format!("http://{}/v1", listener.local_addr().unwrap())
    };
    let other_protocol = Endpoint::start("SSH-2.0-OpenSSH_9.9\r\n").await;
    let without_tls = Endpoint::start(answer(400, "", "")).await;
    for (address, reason) in [
        (closed, Reason::NoConnection),
        (other_protocol.address(), Reason::NoConnection),
        ("https://model.invalid/v1".to_owned(), Reason::NoConnection),
        (without_tls.address_with_tls(), Reason::CertificateOrTls),
    ] {
        assert_eq!(test(&address).await, failed(reason, None), "{address}");
    }
    assert_eq!(other_protocol.received().len(), 1, "no second try");
    let without_tls = without_tls.received();
    assert_eq!(without_tls.len(), 1);
    assert!(
        !without_tls[0].contains(KEY),
        "the key went out without TLS"
    );
}

/// The clock of this test jumps to the next limit when nothing else can happen.
#[tokio::test(start_paused = true)]
async fn no_complete_answer_in_45_s_ends_the_test_without_a_status() {
    let half = answer(
        200,
        "",
        &completion("report_ready", &json!("{}")).to_string(),
    );
    for silent_after in ["", "HTTP/1.1 200 OK\r\n", &half[..half.len() - 5]] {
        let endpoint = Endpoint::start_silent(silent_after).await;
        let start = tokio::time::Instant::now();
        let expected = failed(Reason::NoAnswerInTime, None);
        assert_eq!(test(&endpoint.address()).await, expected, "{silent_after}");
        let waited = start.elapsed();
        assert!(waited >= Duration::from_secs(45), "{waited:?}");
        // The page waits 50 s, and the checks before the test can need 4 s.
        assert!(waited < Duration::from_secs(46), "{waited:?}");
    }
}
