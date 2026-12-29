//! The operations of the model: what Fixes reads, and that no answer and no log line repeats the key.

use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::body::Bytes;
use axum::http::header::CONTENT_TYPE;
use hyper::body::Frame;

use super::contract::{openapi, operations, path_of};
use super::role_check::{as_admin, call, json_request};
use super::*;
use crate::access::{Log, log_everything};

/// The key of the model, which no answer and no log line may have.
pub const KEY: &str = "do-not-show-this-model-key";
pub const SETTINGS: &str = "/api/v1/model-settings";
pub const TESTS: &str = "/api/v1/model-tests";

/// The code of GitHub in `GITHUB_RETURN`, which no log line may have.
pub const CODE: &str = "do-not-show-this-code-of-github";
const GITHUB_RETURN: &str = r#"{"code": "do-not-show-this-code-of-github", "state": "a-state"}"#;

/// The body of a change that Fixes can read. Nothing listens at the address, so a test of it ends at once.
pub fn good_body(path: &str) -> &'static str {
    match path {
        SETTINGS | TESTS => {
            r#"{"address": "http://127.0.0.1:1/v1", "model": "m", "key": "do-not-show-this-model-key"}"#
        }
        "/api/v1/github-registrations" => r#"{"address": "http://127.0.0.1:1"}"#,
        "/api/v1/github-apps" => GITHUB_RETURN,
        "/api/v1/projects" => r#"{"name": "Billing", "repository": "acme/billing"}"#,
        _ if path.ends_with("/limits") => r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#,
        _ if path.starts_with("/api/v1/projects/") => r#"{"role": "viewer"}"#,
        _ => r#"{"is_admin": true}"#,
    }
}

pub fn model_change(path: &str, body: impl Into<Body>) -> Request {
    let method = if path == TESTS {
        Method::POST
    } else {
        Method::PUT
    };
    json_request(method, path, Some("application/json"), body.into())
}

/// Each change that Fixes cannot read, for both operations. Many of them have the key.
pub fn unreadable() -> Vec<Request> {
    let mut requests = Vec::new();
    for path in [SETTINGS, TESTS] {
        let good = good_body(path);
        let mut without_type = model_change(path, good);
        without_type.headers_mut().remove(CONTENT_TYPE);
        requests.push(without_type);
        requests.push(model_change(path, " ".repeat(3 * 1024 * 1024) + good));
        for body in [
            "",
            "{}",
            &json!(KEY).to_string(),
            &good[..good.len() - 1],
            &format!("[{good}]"),
            &json!(["https://models.example", "m", KEY]).to_string(),
            &good.replace("model\"", "model name\""),
            &json!({"address": "https://models.example", "model": "m", "key": null}).to_string(),
            &json!({"address": "https://models.example", "model": KEY, "key": 1}).to_string(),
            &good.replace(KEY, &format!("{KEY}\\r\\nX-Other: 1")),
        ] {
            requests.push(model_change(path, body.to_owned()));
        }
    }
    requests
}

/// Some people put the key in the address. The answer and the log do not repeat it.
#[tokio::test]
async fn an_address_against_the_rule_is_refused_without_its_text() {
    let log = Log::default();
    let _guard = log_everything(&log);
    tracing::trace!("a line of this test");
    for path in [SETTINGS, TESTS] {
        for address in [
            format!("https://name:{KEY}@models.example/v1"),
            format!("https://models.example/v1?key={KEY}"),
            format!("http://models.example/{KEY}"),
        ] {
            let body = json!({"address": address, "model": "m", "key": KEY}).to_string();
            let answer = call(as_admin, 1, model_change(path, body)).await;
            assert_eq!(answer.headers()[CACHE_CONTROL], "no-store");
            let (status, body) = read(answer).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert!(body.contains("address_not_permitted"), "{path}");
            assert!(!body.contains(KEY), "the answer of {path} has the key");
        }
    }
    let text = log.text();
    assert!(
        text.contains("a line of this test"),
        "the log has each level"
    );
    assert!(!text.contains(KEY), "the log has the key");
}

/// Only a test without a key needs the database, which is away here.
#[tokio::test(start_paused = true)]
async fn a_test_with_a_key_does_not_ask_the_database() {
    let tested = call(as_admin, 1, model_change(TESTS, good_body(TESTS))).await;
    let (status, body) = read(tested).await;
    let expected = json!({"reason": "no_connection", "status": null}).to_string();
    assert_eq!((status, body), (StatusCode::OK, expected));
    let without_key = r#"{"address": "http://127.0.0.1:1/v1", "model": "m"}"#;
    let answer = call(as_admin, 1, model_change(TESTS, without_key)).await;
    assert_not_ready(read(answer).await);
}

/// The largest values of the contract are good for Fixes, and one sign more is not.
#[tokio::test(start_paused = true)]
async fn fixes_reads_the_model_change_that_the_contract_describes() {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let schema = &contract["components"]["schemas"]["ModelChange"];
    assert_eq!(schema["required"], json!(["address", "model"]));
    let start = "http://127.0.0.1:1/";
    let with_length = |name: &str, more: usize| {
        let length = schema["properties"][name]["maxLength"].as_u64().unwrap();
        let length = usize::try_from(length).unwrap() + more;
        match name {
            "address" => start.to_owned() + &"a".repeat(length - start.len()),
            _ => "a".repeat(length),
        }
    };
    let fields = schema["properties"].as_object().unwrap();
    let largest: serde_json::Map<_, _> = fields
        .keys()
        .map(|name| (name.clone(), json!(with_length(name, 0))))
        .collect();
    assert_eq!(largest.len(), 3);
    for path in [SETTINGS, TESTS] {
        let operation = &contract["paths"][path][if path == TESTS { "post" } else { "put" }];
        let body = &operation["requestBody"]["content"]["application/json"]["schema"];
        assert_eq!(body["$ref"], "#/components/schemas/ModelChange");
        let good = json!(largest).to_string();
        let answer = call(as_admin, 1, model_change(path, good)).await;
        assert!([200, 503].contains(&answer.status().as_u16()), "{path}");
        for name in fields.keys() {
            let mut longer = largest.clone();
            longer[name] = json!(with_length(name, 1));
            let longer = json!(longer).to_string();
            let refused = refusal(call(as_admin, 1, model_change(path, longer)).await).await;
            assert_eq!(
                refused,
                (400, "invalid_request".to_owned()),
                "{path} {name}"
            );
        }
    }
}

/// The first part of a body whose rest never comes.
struct Endless(Option<&'static str>);

impl hyper::body::Body for Endless {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match self.0.take() {
            Some(start) => Poll::Ready(Some(Ok(Frame::data(start.into())))),
            None => Poll::Pending,
        }
    }
}

/// The role check is over when Fixes reads the body, so a body without an end would keep the role of that moment.
#[tokio::test(start_paused = true)]
async fn a_body_that_does_not_end_is_refused_in_time() {
    for operation in operations() {
        let path = &path_of(&operation.path);
        let method = Method::from_bytes(operation.method.as_bytes()).unwrap();
        let body = Body::new(Endless(Some(&good_body(path)[..10])));
        let request = json_request(method, path, Some("application/json"), body);
        let begin = tokio::time::Instant::now();
        let answer = refusal(call(as_admin, 1, request).await).await;
        assert_eq!(answer, (400, "invalid_request".to_owned()), "{path}");
        assert_eq!(begin.elapsed().as_secs(), 5, "{path}");
    }
}
