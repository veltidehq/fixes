//! The test of a model endpoint: one Chat Completions request with a tool, and a pass or one fixed reason.

use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use serde::Serialize;
use serde_json::{Value, json};
use url::Url;

use super::Error;
use super::client::client;
use crate::secrets::client::is_tls;

/// The page waits 50 s, and the check of the session and the saved key can need 4 s before this.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(45);
const ANSWER_BYTES: usize = 1024 * 1024;
const TOOL: &str = "report_ready";

/// Why a test failed. `ModelTest` in `api/openapi.yaml` has the same names, and a test compares them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NoAnswerInTime,
    CertificateOrTls,
    NoConnection,
    Redirect,
    KeyRefused,
    NotFound,
    TooManyRequests,
    RequestRefused,
    EndpointFailed,
    AnswerNotReadable,
    NoToolCall,
}

/// No field has a text of the endpoint, because it can repeat the key.
#[derive(Debug, PartialEq, Serialize)]
pub struct ModelTest {
    /// `None` is a pass.
    pub reason: Option<Reason>,
    /// The HTTP status of the endpoint. `None` without a complete answer.
    pub status: Option<u16>,
}

pub async fn run(endpoint: &Url, model: &str, key: &str) -> Result<ModelTest, Error> {
    let answer = client(endpoint, key)?
        .post(endpoint.clone())
        .timeout(ANSWER_LIMIT)
        .header(CONTENT_TYPE, "application/json")
        .body(request(model).to_string())
        .send()
        .await;
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return Ok(without_answer(&error)),
    };
    let status = answer.status();
    let reason = match refusal(status) {
        Some(reason) => Some(reason),
        None => match body(answer).await {
            Ok(body) => problem(&body),
            Err(Some(error)) if error.is_timeout() => return Ok(without_answer(&error)),
            Err(_) => Some(Reason::AnswerNotReadable),
        },
    };
    Ok(ModelTest {
        reason,
        status: Some(status.as_u16()),
    })
}

/// NOTE: no limit of tokens, because some models refuse `max_tokens` and others `max_completion_tokens`.
/// The tool is not forced, because a Run asks in the same way.
fn request(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{
            "role": "user",
            "content": "This is a connection test. Call the tool report_ready with ready set to true.",
        }],
        "tools": [{
            "type": "function",
            "function": {
                "name": TOOL,
                "description": "Reports that the connection works.",
                "parameters": {
                    "type": "object",
                    "properties": {"ready": {"type": "boolean"}},
                    "required": ["ready"],
                },
            },
        }],
    })
}

fn without_answer(error: &reqwest::Error) -> ModelTest {
    let reason = if error.is_timeout() {
        Reason::NoAnswerInTime
    } else if is_tls(error) {
        Reason::CertificateOrTls
    } else {
        Reason::NoConnection
    };
    ModelTest {
        reason: Some(reason),
        status: None,
    }
}

/// `None` for a status with which an endpoint gives a chat completion.
fn refusal(status: StatusCode) -> Option<Reason> {
    match status.as_u16() {
        200..300 => None,
        300..400 => Some(Reason::Redirect),
        401 | 403 => Some(Reason::KeyRefused),
        404 => Some(Reason::NotFound),
        429 => Some(Reason::TooManyRequests),
        400..500 => Some(Reason::RequestRefused),
        500..600 => Some(Reason::EndpointFailed),
        _ => Some(Reason::AnswerNotReadable),
    }
}

/// The whole body. Without an error of the connection, it was too large.
async fn body(mut answer: reqwest::Response) -> Result<Vec<u8>, Option<reqwest::Error>> {
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await? {
        if body.len() + part.len() > ANSWER_BYTES {
            return Err(None);
        }
        body.extend_from_slice(&part);
    }
    Ok(body)
}

/// What is wrong with a chat completion. The first choice must call the tool with a JSON object.
fn problem(body: &[u8]) -> Option<Reason> {
    let answer: Value = serde_json::from_slice(body).unwrap_or_default();
    let message = &answer["choices"][0]["message"];
    if !message.is_object() {
        return Some(Reason::AnswerNotReadable);
    }
    let is_our_call = |call: &Value| {
        let function = &call["function"];
        let arguments = function["arguments"].as_str().unwrap_or_default();
        let arguments: Value = serde_json::from_str(arguments).unwrap_or_default();
        function["name"] == TOOL && arguments.is_object()
    };
    let calls = message["tool_calls"].as_array();
    let has_call = calls.is_some_and(|calls| calls.iter().any(is_our_call));
    (!has_call).then_some(Reason::NoToolCall)
}
