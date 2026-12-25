//! A stand-in for a model endpoint. It answers with exact bytes, so that an answer can also end early.

use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub struct Endpoint {
    port: u16,
    received: Arc<Mutex<Vec<String>>>,
}

impl Endpoint {
    /// Gives `answer` to each request and closes the connection.
    pub async fn start(answer: impl Into<Vec<u8>>) -> Self {
        let answer = answer.into();
        Self::serve(answer, false).await
    }

    /// Sends `answer`, and then nothing more on an open connection.
    pub async fn start_silent(answer: impl Into<Vec<u8>>) -> Self {
        let answer = answer.into();
        Self::serve(answer, true).await
    }

    async fn serve(answer: Vec<u8>, stays_open: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let requests = received.clone();
        tokio::spawn(async move {
            let mut open = Vec::new();
            while let Ok((mut stream, _)) = listener.accept().await {
                let request = read_request(&mut stream).await;
                requests.lock().unwrap().push(request);
                stream.write_all(&answer).await.unwrap();
                if stays_open {
                    open.push(stream);
                }
            }
        });
        Self { port, received }
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn address_with_tls(&self) -> String {
        format!("https://127.0.0.1:{}/v1", self.port)
    }

    /// Each connection with what came on it, the oldest first.
    pub fn received(&self) -> Vec<String> {
        self.received.lock().unwrap().clone()
    }
}

/// The head and the whole body of a request, or what came before the client gave up.
async fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut part = [0; 4096];
    loop {
        let text = String::from_utf8_lossy(&request).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                let is_length = name.eq_ignore_ascii_case("content-length");
                is_length.then(|| value.trim().parse::<usize>().unwrap())
            });
            if body.len() >= length.unwrap_or(0) {
                return text;
            }
        }
        // A TLS client starts with this byte and waits for an answer.
        if request.first() == Some(&0x16) {
            return text;
        }
        match stream.read(&mut part).await {
            Ok(0) | Err(_) => return text,
            Ok(length) => request.extend_from_slice(&part[..length]),
        }
    }
}

/// An answer of HTTP/1.1 with this status, these headers and this body.
pub fn answer(status: u16, headers: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status} Text\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n{body}"
    )
}
