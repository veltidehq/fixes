//! A GitHub that answers each request as a test says, and keeps what it got.

use std::collections::HashMap;
use std::future::pending;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aws_lc_rs::encoding::{AsDer, Pkcs8V1Der};
use aws_lc_rs::rsa::{KeyPair, KeySize};
use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::sleep;

#[derive(Clone, Debug)]
pub struct Received {
    /// For example `GET /api/v3/app`, without the query.
    pub operation: String,
    pub query: HashMap<String, String>,
    pub headers: HeaderMap,
    /// `null` for a request without a body.
    pub body: Value,
}

pub enum Reply {
    Json(u16, Value),
    /// The status, one header and a text.
    Text(u16, &'static str, &'static str, String),
    /// The reply after this time.
    After(Duration, Box<Reply>),
    Silence,
}

pub struct GitHub {
    pub address: String,
    received: Arc<Mutex<Vec<Received>>>,
}

impl GitHub {
    pub async fn start(
        answer: impl Fn(&Received) -> Reply + Clone + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let received = Arc::<Mutex<Vec<Received>>>::default();
        let kept = received.clone();
        let handler = async move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
            let query = url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes());
            let request = Received {
                operation: format!("{method} {}", uri.path()),
                query: query.into_owned().collect(),
                headers,
                body: serde_json::from_slice(&body).unwrap_or_default(),
            };
            kept.lock().unwrap().push(request.clone());
            send(answer(&request)).await
        };
        let router = Router::new().fallback(handler);
        tokio::spawn(async move { axum::serve(listener, router).await });
        Self { address, received }
    }

    pub fn received(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

async fn send(mut reply: Reply) -> Response {
    loop {
        reply = match reply {
            Reply::Json(status, body) => {
                let status = StatusCode::from_u16(status).unwrap();
                return (status, axum::Json(body)).into_response();
            }
            Reply::Text(status, name, value, text) => {
                let status = StatusCode::from_u16(status).unwrap();
                return (status, [(name, value)], text).into_response();
            }
            Reply::After(time, reply) => {
                sleep(time).await;
                *reply
            }
            Reply::Silence => pending().await,
        };
    }
}

/// A server that sends only a part of each answer. Then it closes the connection, or it is silent.
/// Gives its address and its connections.
pub async fn half_an_answer(closes: bool) -> (String, Arc<AtomicU32>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let connections = Arc::<AtomicU32>::default();
    let counted = connections.clone();
    tokio::spawn(async move {
        loop {
            let (mut client, _) = listener.accept().await.unwrap();
            counted.fetch_add(1, Ordering::SeqCst);
            // The whole request fits: a rest of it would reset the connection before the client has the part.
            let _ = client.read(&mut [0; 8192]).await.unwrap();
            let part = b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\n{\"id\": 4101";
            client.write_all(part).await.unwrap();
            if !closes {
                pending::<()>().await;
            }
        }
    });
    (address, connections)
}

/// A server that reads each request and closes the connection without an answer. Gives its address and its connections.
pub async fn hangs_up() -> (String, Arc<AtomicU32>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let connections = Arc::<AtomicU32>::default();
    let counted = connections.clone();
    tokio::spawn(async move {
        loop {
            let (mut client, _) = listener.accept().await.unwrap();
            counted.fetch_add(1, Ordering::SeqCst);
            // The whole request fits, as in `half_an_answer`.
            let _ = client.read(&mut [0; 8192]).await.unwrap();
        }
    });
    (address, connections)
}

/// A new RSA key as text. NOTE: made at run time, because CodeQL refuses a key in the source.
pub fn private_key() -> String {
    let key = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let der: Pkcs8V1Der<'_> = key.as_der().unwrap();
    let text = STANDARD.encode(der.as_ref());
    let lines: Vec<_> = text.as_bytes().chunks(64).collect();
    let lines = String::from_utf8(lines.join(&b'\n')).unwrap();
    format!("-----BEGIN PRIVATE KEY-----\n{lines}\n-----END PRIVATE KEY-----\n")
}
