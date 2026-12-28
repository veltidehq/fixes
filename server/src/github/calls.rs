//! Each call that Fixes can send to GitHub. No other code sends one, and none can merge, approve or write a branch.

use std::time::Duration;

use axum::http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

use super::Error;
use super::connect::Code;
use super::failure::{Reason, Stopped};
use super::manifest::Rights;
use super::token::{ListToken, Signature};
use crate::secrets::client::{builder, is_tls};

/// For one request with its whole answer.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(10);
pub const ANSWER_BYTES: usize = 5 * 1024 * 1024;
/// The most that GitHub gives on one page. A page with less is the last one.
pub const PAGE_SIZE: usize = 100;
const VERSION: HeaderName = HeaderName::from_static("x-github-api-version");

/// The closed list.
enum Call<'a> {
    /// Gives the App of a new registration with its credentials, one time.
    Exchange(&'a Code),
    App(&'a Signature),
    Installations(&'a Signature, usize),
    /// Makes a token for one installation, with the limits in the body.
    NewToken(&'a Signature, u64, Value),
    /// The repositories of the installation of the token.
    Repositories(&'a ListToken, usize),
}

impl Call<'_> {
    fn parts(self) -> (Method, String, Option<String>, Option<Value>) {
        let (get, post) = (Method::GET, Method::POST);
        match self {
            Self::Exchange(code) => {
                let code = code.as_str();
                (
                    post,
                    format!("/app-manifests/{code}/conversions"),
                    None,
                    None,
                )
            }
            Self::App(signature) => (get, "/app".to_owned(), Some(signature.bearer()), None),
            Self::Installations(signature, page) => (
                get,
                format!("/app/installations?per_page={PAGE_SIZE}&page={page}"),
                Some(signature.bearer()),
                None,
            ),
            Self::NewToken(signature, installation, limits) => (
                post,
                format!("/app/installations/{installation}/access_tokens"),
                Some(signature.bearer()),
                Some(limits),
            ),
            Self::Repositories(token, page) => (
                get,
                format!("/installation/repositories?per_page={PAGE_SIZE}&page={page}"),
                Some(token.bearer()),
                None,
            ),
        }
    }
}

#[derive(Deserialize)]
pub struct Account {
    pub login: String,
}

/// The App as GitHub describes it.
#[derive(Deserialize)]
pub struct App {
    pub id: u64,
    pub name: String,
    pub html_url: String,
    pub owner: Account,
    pub permissions: Rights,
}

/// NOTE: without `Debug`, because it has the credentials. The client secret of the answer goes away here.
#[derive(Deserialize)]
pub struct NewApp {
    #[serde(flatten)]
    pub app: App,
    pub pem: String,
    pub webhook_secret: String,
}

#[derive(Deserialize)]
pub struct Installation {
    pub id: u64,
    pub account: Account,
    /// What the account accepted. It can be less than the App asks for now.
    pub permissions: Rights,
    pub suspended_at: Option<String>,
}

#[derive(Deserialize)]
pub struct Repository {
    pub id: u64,
    pub full_name: String,
}

#[derive(Deserialize)]
pub struct RepositoryPage {
    pub total_count: usize,
    pub repositories: Vec<Repository>,
}

#[derive(Deserialize)]
pub struct RepositoryId {
    pub id: u64,
}

/// NOTE: without `Debug`, because it has the token.
#[derive(Deserialize)]
pub struct NewToken {
    pub token: String,
    pub permissions: Rights,
    pub repository_selection: Option<String>,
    pub repositories: Option<Vec<RepositoryId>>,
}

/// A readable answer with its HTTP status.
pub struct Answer<T> {
    pub status: u16,
    pub body: T,
}

/// The API of one GitHub server.
pub struct Api {
    base: String,
    http: reqwest::Client,
}

impl Api {
    /// `address` is the one of the saved registration or App.
    pub fn at(address: &str) -> Result<Self, Error> {
        let url = Url::parse(address).map_err(|_| Error::Client)?;
        let headers = [
            (ACCEPT, "application/vnd.github+json"),
            (VERSION, "2022-11-28"),
        ];
        let headers = headers.map(|(name, value)| (name, HeaderValue::from_static(value)));
        let http = builder(&url)
            .user_agent("fixes")
            .timeout(ANSWER_LIMIT)
            .default_headers(HeaderMap::from_iter(headers));
        Ok(Self {
            base: base(address),
            http: http.build().map_err(|_| Error::Client)?,
        })
    }

    pub async fn exchange(&self, code: &Code) -> Result<Answer<NewApp>, Stopped> {
        self.ask(Call::Exchange(code)).await
    }

    pub async fn app(&self, signature: &Signature) -> Result<Answer<App>, Stopped> {
        self.ask(Call::App(signature)).await
    }

    /// The first page is 1.
    pub async fn installations(
        &self,
        signature: &Signature,
        page: usize,
    ) -> Result<Answer<Vec<Installation>>, Stopped> {
        self.ask(Call::Installations(signature, page)).await
    }

    pub async fn new_token(
        &self,
        signature: &Signature,
        installation: u64,
        limits: Value,
    ) -> Result<Answer<NewToken>, Stopped> {
        self.ask(Call::NewToken(signature, installation, limits))
            .await
    }

    /// The first page is 1.
    pub async fn repositories(
        &self,
        token: &ListToken,
        page: usize,
    ) -> Result<Answer<RepositoryPage>, Stopped> {
        self.ask(Call::Repositories(token, page)).await
    }

    /// The one way to send. A failure has no text of GitHub, because it can repeat a credential.
    async fn ask<T: DeserializeOwned>(&self, call: Call<'_>) -> Result<Answer<T>, Stopped> {
        let (method, path, bearer, body) = call.parts();
        let mut request = self.http.request(method, format!("{}{path}", self.base));
        if let Some(bearer) = bearer {
            let bearer = HeaderValue::from_str(&bearer);
            let mut bearer = bearer.map_err(|_| Stopped::by(Reason::AnswerNotReadable, None))?;
            // No log shows a header with this mark.
            bearer.set_sensitive(true);
            request = request.header(AUTHORIZATION, bearer);
        }
        if let Some(body) = body {
            request = request.header(CONTENT_TYPE, JSON).body(body.to_string());
        }
        let answer = request
            .send()
            .await
            .map_err(|error| without_answer(&error))?;
        let status = answer.status();
        if let Some(reason) = refusal(status, answer.headers()) {
            return Err(Stopped::by(reason, Some(status.as_u16())));
        }
        let status = status.as_u16();
        let not_readable = || Stopped::by(Reason::AnswerNotReadable, Some(status));
        let body = match read(answer).await {
            Ok(body) => body,
            Err(Some(error)) => return Err(without_answer(&error)),
            Err(None) => return Err(not_readable()),
        };
        let body = serde_json::from_slice(&body).map_err(|_| not_readable())?;
        Ok(Answer { status, body })
    }
}

const JSON: &str = "application/json";

/// Where the API of a GitHub server is.
pub fn base(address: &str) -> String {
    match address {
        "https://github.com" => "https://api.github.com".to_owned(),
        _ => format!("{address}/api/v3"),
    }
}

fn without_answer(error: &reqwest::Error) -> Stopped {
    let reason = if error.is_timeout() {
        Reason::NoAnswerInTime
    } else if is_tls(error) {
        Reason::CertificateOrTls
    } else {
        Reason::NoConnection
    };
    Stopped::by(reason, None)
}

/// `None` for a status with which GitHub gives what Fixes asked for.
fn refusal(status: StatusCode, headers: &HeaderMap) -> Option<Reason> {
    let has_no_request_left = || {
        let left = headers.get("x-ratelimit-remaining");
        left.is_some_and(|left| left == "0") || headers.contains_key("retry-after")
    };
    match status.as_u16() {
        200..300 => None,
        300..400 => Some(Reason::Redirect),
        401 => Some(Reason::KeyRefused),
        403 if has_no_request_left() => Some(Reason::TooManyRequests),
        404 => Some(Reason::NotFound),
        429 => Some(Reason::TooManyRequests),
        400..500 => Some(Reason::RequestRefused),
        500..600 => Some(Reason::GithubFailed),
        _ => Some(Reason::AnswerNotReadable),
    }
}

/// The whole body. Without an error of the connection, it was too large.
async fn read(mut answer: reqwest::Response) -> Result<Vec<u8>, Option<reqwest::Error>> {
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await? {
        if body.len() + part.len() > ANSWER_BYTES {
            return Err(None);
        }
        body.extend_from_slice(&part);
    }
    Ok(body)
}
