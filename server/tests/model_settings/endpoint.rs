//! A model endpoint for tests. It listens on a loopback port, keeps each request and answers as the test says.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, LOCATION};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

use crate::TestResult;

/// A text that only the endpoint has. Fixes must not show or log it, because such a text can repeat the key.
pub(crate) const ENDPOINT_TEXT: &str = "internal-text-of-the-endpoint-7c1e";

/// What the endpoint does with each request.
#[derive(Clone, Debug)]
pub(crate) enum Behaviour {
    /// A chat completion whose first choice calls the tool of the request with a JSON object.
    CallsTheTool,
    /// The same call with this text as its arguments.
    CallsTheToolWith(&'static str),
    /// A chat completion whose first choice has this message.
    Message(Value),
    /// This status, with a body that repeats the key of the request.
    Status(u16),
    /// A redirect with this status to this address.
    Redirect(u16, String),
    /// 200 with exactly this body.
    Body(String),
}

/// A request as the endpoint got it.
#[derive(Clone, Debug)]
pub(crate) struct Received {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub content_type: Option<String>,
    pub body: String,
}

struct Shared {
    behaviour: Mutex<Behaviour>,
    received: Mutex<Vec<Received>>,
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Endpoint {
    shared: Arc<Shared>,
    port: u16,
}

impl Endpoint {
    pub(crate) async fn start(behaviour: Behaviour) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            behaviour: Mutex::new(behaviour),
            received: Mutex::default(),
        });
        let router = Router::new().fallback(answer).with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        Ok(Self { shared, port })
    }

    /// The address that an Admin enters: the endpoint adds `/chat/completions` to it.
    pub(crate) fn address(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    /// The same endpoint with `https`, which it does not speak.
    pub(crate) fn address_with_tls(&self) -> String {
        format!("https://127.0.0.1:{}/v1", self.port)
    }

    pub(crate) fn set(&self, behaviour: Behaviour) {
        *locked(&self.shared.behaviour) = behaviour;
    }

    /// Each request since the start or the last call, the oldest first.
    pub(crate) fn take_received(&self) -> Vec<Received> {
        std::mem::take(&mut *locked(&self.shared.received))
    }
}

async fn answer(
    State(shared): State<Arc<Shared>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let header = |name| {
        let value = headers.get(name).map(|value| value.to_str().unwrap_or(""));
        value.map(str::to_owned)
    };
    let request = Received {
        method: method.to_string(),
        path: uri.to_string(),
        authorization: header(AUTHORIZATION),
        content_type: header(CONTENT_TYPE),
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    let key = request.authorization.clone().unwrap_or_default();
    let asked: Value = serde_json::from_str(&request.body).unwrap_or_default();
    locked(&shared.received).push(request);

    let behaviour = locked(&shared.behaviour).clone();
    let tool = &asked["tools"][0]["function"]["name"];
    match behaviour {
        Behaviour::CallsTheTool => completion(&asked, &tool_call(tool, r#"{"ready": true}"#)),
        Behaviour::CallsTheToolWith(arguments) => completion(&asked, &tool_call(tool, arguments)),
        Behaviour::Message(message) => completion(&asked, &message),
        Behaviour::Status(status) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::IM_A_TEAPOT);
            // A real endpoint repeats a part of a wrong key in its message.
            let text = format!("Incorrect API key provided: {key}. {ENDPOINT_TEXT}");
            let body = json!({"error": {"message": text, "type": "invalid_request_error"}});
            (status, axum::Json(body)).into_response()
        }
        Behaviour::Redirect(status, location) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::IM_A_TEAPOT);
            (status, [(LOCATION, location)], ENDPOINT_TEXT).into_response()
        }
        Behaviour::Body(body) => {
            (StatusCode::OK, [(CONTENT_TYPE, "application/json")], body).into_response()
        }
    }
}

/// The message of an assistant that calls one tool.
pub(crate) fn tool_call(name: &Value, arguments: &str) -> Value {
    json!({
        "role": "assistant",
        "content": null,
        "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": name, "arguments": arguments},
        }],
    })
}

fn completion(asked: &Value, message: &Value) -> Response {
    let has_call = message["tool_calls"].is_array();
    let body = json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 1_798_000_000,
        "model": asked["model"],
        "choices": [{
            "index": 0,
            "message": message,
            "finish_reason": if has_call { "tool_calls" } else { "stop" },
        }],
        "usage": {"prompt_tokens": 40, "completion_tokens": 9, "total_tokens": 49},
    });
    axum::Json(body).into_response()
}

/// A loopback port where nothing listens.
/// NOTE: another program can take the port before Fixes connects. Then the reason of the test can be another one.
pub(crate) fn closed_address() -> TestResult<String> {
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    Ok(format!("http://127.0.0.1:{port}/v1"))
}

/// A port that takes a connection and sends bytes that are no HTTP. Gives its address and its connections.
pub(crate) async fn not_http() -> TestResult<(String, Arc<Mutex<u32>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = format!("http://127.0.0.1:{}/v1", listener.local_addr()?.port());
    let connections = Arc::new(Mutex::new(0));
    let counted = connections.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            *locked(&counted) += 1;
            // The answer of a port for another protocol.
            let sent = client.write_all(b"SSH-2.0-OpenSSH_9.9\r\n").await;
            let ended = client.shutdown().await;
            drop((sent, ended));
        }
    });
    Ok((address, connections))
}

pub(crate) fn connections(counter: &Mutex<u32>) -> u32 {
    *locked(counter)
}
