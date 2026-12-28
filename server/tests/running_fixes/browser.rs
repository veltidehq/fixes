//! A browser of a test: it keeps cookies and sends them back.

use std::collections::BTreeMap;
use std::error::Error;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const ANSWER_LIMIT: Duration = Duration::from_secs(20);
/// The largest name and value of one cookie that each browser keeps.
const COOKIE_LIMIT: usize = 4096;

/// Keeps cookies and sends them back, as a browser does. It follows no redirect.
pub struct Browser {
    url: String,
    pub cookies: BTreeMap<String, String>,
    /// Each cookie value that the program sent, also the ones that it cleared later.
    pub cookie_values: Vec<String>,
}

impl Browser {
    /// A browser without cookies for the program at `url`.
    pub fn at(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            cookies: BTreeMap::new(),
            cookie_values: Vec::new(),
        }
    }

    /// The address of the program, which is also the `Origin` of its pages.
    pub fn address(&self) -> &str {
        &self.url
    }

    pub async fn get(&mut self, path: &str) -> TestResult<Answer> {
        self.send("GET", path, None).await
    }

    /// A request with the `Origin` that a browser adds to a request that is not a GET.
    pub async fn send(
        &mut self,
        method: &str,
        path: &str,
        origin: Option<&str>,
    ) -> TestResult<Answer> {
        self.send_body(method, path, origin, None).await
    }

    /// A request from a page of Fixes with a JSON body.
    pub async fn send_json(&mut self, method: &str, path: &str, body: &str) -> TestResult<Answer> {
        let (origin, content) = (self.url.clone(), ("application/json", body));
        self.send_body(method, path, Some(&origin), Some(content))
            .await
    }

    /// `content` is the `Content-Type`, which a request can leave out, and the body.
    pub async fn send_body(
        &mut self,
        method: &str,
        path: &str,
        origin: Option<&str>,
        content: Option<(&str, &str)>,
    ) -> TestResult<Answer> {
        let address = self.url.trim_start_matches("http://");
        let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\n");
        if let Some((content_type, body)) = content {
            if !content_type.is_empty() {
                request += &format!("Content-Type: {content_type}\r\n");
            }
            request += &format!("Content-Length: {}\r\n", body.len());
        }
        if let Some(origin) = origin {
            request += &format!("Origin: {origin}\r\n");
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self.cookies.iter().collect();
            let cookies = cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"));
            request += &format!("Cookie: {}\r\n", cookies.collect::<Vec<_>>().join("; "));
        }
        request += "Connection: close\r\n\r\n";
        request += content.map_or("", |(_, body)| body);

        let mut stream = TcpStream::connect(address).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut response = String::new();
        timeout(ANSWER_LIMIT, stream.read_to_string(&mut response)).await??;
        let answer = Answer::read(&response)?;
        for cookie in answer.headers("set-cookie") {
            let (pair, attributes) = cookie.split_once(';').unwrap_or((cookie, ""));
            let (name, value) = pair.split_once('=').ok_or("a cookie without a value")?;
            if pair.len() > COOKIE_LIMIT {
                return Err(format!("a browser drops {name}: {} bytes", pair.len()).into());
            }
            let has = |wanted| attributes.split(';').any(|one| one.trim() == wanted);
            if name.starts_with("__Host-") && !(has("Secure") && has("Path=/")) {
                return Err(format!("a browser refuses {name}: {attributes}").into());
            }
            if value.is_empty() || attributes.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
                self.cookie_values.push(value.to_owned());
            }
        }
        Ok(answer)
    }
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    headers: Vec<(String, String)>,
    pub body: String,
}

impl Answer {
    fn read(response: &str) -> TestResult<Self> {
        let (head, body) = response.split_once("\r\n\r\n").ok_or("no HTTP response")?;
        let mut lines = head.split("\r\n");
        let status = lines.next().and_then(|line| line.split(' ').nth(1));
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        Ok(Self {
            status: status.ok_or("no HTTP status")?.parse()?,
            headers,
            body: body.to_owned(),
        })
    }

    /// Each value of the header `name`, which is in small letters.
    pub fn headers(&self, name: &str) -> Vec<&str> {
        let named = self.headers.iter().filter(|(header, _)| header == name);
        named.map(|(_, value)| value.as_str()).collect()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers(name).first().copied()
    }

    /// The whole `Set-Cookie` value of the cookie `name`.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        let mut cookies = self.headers("set-cookie").into_iter();
        cookies.find(|cookie| cookie.starts_with(&format!("{name}=")))
    }

    pub fn json(&self) -> TestResult<Value> {
        Ok(serde_json::from_str(&self.body)?)
    }
}
