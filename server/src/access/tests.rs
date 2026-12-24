//! The sign-in with the test provider and without a database. Where a sign-in would be saved, it ends in `server`.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::Form;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::net::TcpListener;
use tokio::time::Instant;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;
use url::Url;

use super::cookies::Attempt;
use super::identity_provider::{CLIENT_ID, CLIENT_SECRET, Person, Provider as Peer, Token};
use super::provider::Provider;
use super::{Access, Error, Settings};

mod tls;

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

/// `/projects?tab=people&team=a%2Bb#top` as a browser sends it: each part can get lost on the way.
const PAGE: &str = "%2Fprojects%3Ftab%3Dpeople%26team%3Da%252Bb%23top";

const ADA: Person = Person {
    subject: "subject-of-ada",
    email: Some("ada@example.com"),
    email_verified: Some(true),
    name: Some("Ada Lovelace"),
};

fn settings(issuer: &str) -> Result<Settings, Error> {
    Settings::read(|name| {
        let value = match name {
            "FIXES_OIDC_ISSUER" => issuer,
            "FIXES_OIDC_CLIENT_ID" => CLIENT_ID,
            "FIXES_OIDC_CLIENT_SECRET" => CLIENT_SECRET,
            "FIXES_FIRST_ADMIN" => "ada@example.com",
            _ => return None,
        };
        Some(value.to_owned())
    })
}

fn client(issuer: &str) -> TestResult<Provider> {
    let Settings { url, sign_in } = settings(issuer)?;
    Ok(Provider::new(sign_in.ok_or("no settings")?, &url)?)
}

fn code_of(callback: &str) -> TestResult<String> {
    let callback = Url::parse(callback)?;
    let code = callback.query_pairs().find(|(name, _)| name == "code");
    Ok(code.ok_or("no code")?.1.into_owned())
}

/// What a sign-in with this token gives, up to the database.
async fn finish(peer: &Peer, person: Person, token: Token) -> TestResult<String> {
    let client = client(peer.issuer())?;
    let (address, attempt) = client.start("/".to_owned()).await?;
    let code = code_of(&peer.approve(address.as_str(), person, token)?)?;
    Ok(match client.finish(code, &attempt).await {
        Ok(identity) => {
            assert_eq!(identity.issuer, peer.issuer());
            assert_eq!(identity.subject, person.subject);
            assert_eq!(identity.email.as_deref(), person.email);
            assert!(identity.is_email_verified);
            identity.name
        }
        Err(error) => error.to_string(),
    })
}

#[tokio::test]
async fn each_wrong_token_is_refused_for_its_own_reason() -> TestResult {
    let peer = Peer::start().await?;
    for (token, expected) in [
        (Token::Good, "Ada Lovelace"),
        (Token::WrongIssuer, "refused: issuer"),
        (Token::WrongAudience, "refused: audience"),
        (Token::SecondAudience, "refused: audience"),
        (Token::WrongSignature, "refused: signature"),
        (Token::WrongNonce, "refused: nonce"),
        (Token::Expired, "refused: expired"),
        (Token::Unsigned, "refused: signature"),
        (Token::SignedWithClientSecret, "refused: signature"),
    ] {
        assert_eq!(finish(&peer, ADA, token).await?, expected, "{token:?}");
    }
    assert_eq!(peer.tokens_given(), 9, "Fixes refused, not the provider");
    let nameless = Person { name: None, ..ADA };
    let name = finish(&peer, nameless, Token::Good).await?;
    assert_eq!(name, "ada@example.com");
    Ok(())
}

#[tokio::test]
async fn each_sign_in_has_random_values_of_its_own() -> TestResult {
    let peer = Peer::start().await?;
    let client = client(peer.issuer())?;
    let (_, one) = client.start("/".to_owned()).await?;
    let (_, other) = client.start("/".to_owned()).await?;
    assert_ne!(one.state, other.state);
    assert_ne!(one.nonce, other.nonce);
    assert_ne!(one.verifier, other.verifier);
    // As base64url: 128 bits for the state and the nonce, 256 bits for the verifier.
    for (value, least) in [(&one.state, 22), (&one.nonce, 22), (&one.verifier, 43)] {
        assert!(
            value.len() >= least,
            "{} of {least} characters",
            value.len()
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_provider_gets_the_scopes_and_the_address_of_the_return() -> TestResult {
    let peer = Peer::start().await?;
    let (address, _) = client(peer.issuer())?.start("/".to_owned()).await?;
    let said: HashMap<_, _> = address.query_pairs().into_owned().collect();
    assert_eq!(said["scope"], "openid email profile");
    let callback = "http://127.0.0.1:8080/sign-in/callback";
    assert_eq!(said["redirect_uri"], callback);
    assert_eq!(said["code_challenge_method"], "S256");
    Ok(())
}

#[tokio::test]
async fn a_changed_verifier_gets_no_token() -> TestResult {
    let peer = Peer::start().await?;
    let client = client(peer.issuer())?;
    let (address, attempt) = client.start("/".to_owned()).await?;
    let code = code_of(&peer.approve(address.as_str(), ADA, Token::Good)?)?;
    let changed = Attempt {
        verifier: format!("{}x", attempt.verifier),
        ..attempt
    };
    let error = client.finish(code, &changed).await.err().ok_or("a token")?;
    assert_eq!(error.to_string(), "provider: invalid_grant");
    assert_eq!((peer.token_requests(), peer.tokens_given()), (1, 0));
    Ok(())
}

/// A provider that answers what a test says. `changes` go over the usual metadata.
struct OddPeer {
    issuer: String,
    /// The forms that the token endpoint got.
    forms: Arc<Mutex<Vec<HashMap<String, String>>>>,
}

async fn odd_peer(
    changes: Value,
    token: (StatusCode, &'static str, String),
) -> TestResult<OddPeer> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("http://{}", listener.local_addr()?);
    let mut metadata = json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
    });
    for (name, value) in changes.as_object().ok_or("no object")? {
        metadata[name] = value.clone();
    }
    let forms = Arc::<Mutex<Vec<_>>>::default();
    let seen = forms.clone();
    let answer = async move |Form(form)| {
        seen.lock().unwrap().push(form);
        let (status, content_type, body) = token;
        (status, [(CONTENT_TYPE, content_type)], body)
    };
    let router = Router::new()
        .route(
            "/.well-known/openid-configuration",
            get(axum::Json(metadata)),
        )
        .route("/keys", get(axum::Json(json!({"keys": []}))))
        .route("/token", post(answer));
    tokio::spawn(async move { axum::serve(listener, router).await });
    Ok(OddPeer { issuer, forms })
}

fn no_token() -> (StatusCode, &'static str, String) {
    (StatusCode::NOT_FOUND, "text/plain", String::new())
}

async fn start_failure(issuer: &str) -> TestResult<String> {
    let started = client(issuer)?.start("/".to_owned()).await;
    Ok(started.err().ok_or("it started")?.to_string())
}

#[tokio::test]
async fn an_address_without_protection_is_never_called() -> TestResult {
    for name in ["authorization_endpoint", "token_endpoint", "jwks_uri"] {
        let changes = json!({name: "http://accounts.example/x"});
        let peer = odd_peer(changes, no_token()).await?;
        let failure = start_failure(&peer.issuer).await?;
        assert_eq!(failure, "provider: unprotected_address", "{name}");
    }
    let good = odd_peer(json!({}), no_token()).await?;
    assert!(client(&good.issuer)?.start("/".to_owned()).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn a_provider_with_wrong_answers_stops_the_sign_in() -> TestResult {
    let other = odd_peer(json!({"issuer": "https://accounts.example"}), no_token()).await?;
    let failure = start_failure(&other.issuer).await?;
    assert_eq!(failure, "provider: metadata_of_another_issuer");

    let large = json!({"service_documentation": "x".repeat(1024 * 1024)});
    let large = odd_peer(large, no_token()).await?;
    let failure = start_failure(&large.issuer).await?;
    assert_eq!(failure, "provider: answer_is_too_large");

    // Discovery adds its own path, so `/keys` gives a 404 for it.
    let missing = format!("{}/keys", large.issuer);
    let failure = start_failure(&missing).await?;
    assert_eq!(failure, "provider: no_metadata_or_keys");

    let closed = start_failure("http://127.0.0.1:1").await?;
    assert_eq!(closed, "provider: no_connection");
    Ok(())
}

#[tokio::test]
async fn a_redirect_of_the_provider_is_not_followed() -> TestResult {
    let good = Peer::start().await?;
    let target = format!("{}/.well-known/openid-configuration", good.issuer());
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("http://{}", listener.local_addr()?);
    let away = async move || axum::response::Redirect::temporary(&target);
    let router = Router::new().fallback(away);
    tokio::spawn(async move { axum::serve(listener, router).await });
    let failure = start_failure(&issuer).await?;
    assert_eq!(failure, "provider: no_metadata_or_keys");
    Ok(())
}

/// The clock of this test jumps to the next limit when nothing else can happen.
#[tokio::test(start_paused = true)]
async fn a_silent_provider_ends_the_sign_in_in_time() -> TestResult {
    let silent = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("http://{}", silent.local_addr()?);
    let limit = Duration::from_secs(11);
    let begin = Instant::now();
    let failure = tokio::time::timeout(limit, start_failure(&issuer)).await??;
    assert_eq!(failure, "provider: no_answer_in_time");
    assert!(begin.elapsed() >= Duration::from_secs(10), "too early");
    Ok(())
}

#[tokio::test]
async fn the_client_secret_goes_in_the_body_only_when_the_provider_wants_it() -> TestResult {
    for (methods, is_in_body) in [
        (json!(["client_secret_post"]), true),
        (json!(["client_secret_post", "client_secret_basic"]), false),
        (Value::Null, false),
    ] {
        let changes = json!({"token_endpoint_auth_methods_supported": methods});
        let peer = odd_peer(changes, no_token()).await?;
        let client = client(&peer.issuer)?;
        let (_, attempt) = client.start("/".to_owned()).await?;
        assert!(client.finish("a-code".to_owned(), &attempt).await.is_err());
        let forms = peer.forms.lock().unwrap();
        let secret = forms[0].get("client_secret").map(String::as_str);
        assert_eq!(secret, is_in_body.then_some(CLIENT_SECRET), "{methods}");
    }
    Ok(())
}

#[derive(Clone, Default)]
pub(super) struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(text);
        Ok(text.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Log {
    type Writer = Self;

    fn make_writer(&self) -> Self {
        self.clone()
    }
}

impl Log {
    pub(super) fn subscriber(&self) -> impl tracing::Subscriber + Send + Sync + use<> {
        let subscriber = tracing_subscriber::fmt().with_writer(self.clone());
        subscriber.with_ansi(false).finish()
    }

    pub(super) fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

/// The two sign-in addresses, with a database that refuses each connection.
fn routes(issuer: &str) -> TestResult<Router> {
    let pool = PgPool::connect_lazy("postgres://fixes@127.0.0.1:1/fixes")?;
    let access = Access::new(pool, settings(issuer)?)?;
    Ok(super::sign_in_routes().with_state(access))
}

async fn open(routes: &Router, path: &str, cookie: &str) -> TestResult<Response> {
    let request = Request::get(path)
        .header(COOKIE, cookie)
        .body(Body::empty())?;
    Ok(routes.clone().oneshot(request).await?)
}

fn header(answer: &Response, name: axum::http::HeaderName) -> TestResult<&str> {
    Ok(answer.headers().get(name).ok_or("no header")?.to_str()?)
}

/// Starts a sign-in. Gives the address of the provider, and the cookie as the browser sends it back.
async fn begin(routes: &Router) -> TestResult<(Url, String)> {
    let start = open(routes, &format!("/sign-in?return_to={PAGE}"), "").await?;
    assert_eq!(header(&start, CACHE_CONTROL)?, "no-store");
    let cookie = header(&start, SET_COOKIE)?;
    let cookie = cookie.split(';').next().ok_or("no cookie")?.to_owned();
    Ok((Url::parse(header(&start, LOCATION)?)?, cookie))
}

fn state_of(address: &Url) -> TestResult<String> {
    let state = address.query_pairs().find(|(name, _)| name == "state");
    Ok(state.ok_or("no state")?.1.into_owned())
}

fn assert_failed(answer: &Response, reason: &str, return_to: &str) -> TestResult {
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(header(answer, CACHE_CONTROL)?, "no-store");
    let expected = format!("/sign-in-failed?reason={reason}&return_to={return_to}");
    assert_eq!(header(answer, LOCATION)?, expected);
    let cookie = header(answer, SET_COOKIE)?;
    assert!(cookie.starts_with("__Host-fixes-sign-in=;"), "{cookie}");
    assert!(cookie.ends_with("Max-Age=0"), "{cookie}");
    let cookies = answer.headers().get_all(SET_COOKIE).iter().count();
    assert_eq!(cookies, 1, "a failure sets no session cookie");
    Ok(())
}

#[tokio::test]
async fn a_token_answer_that_is_not_json_stays_out_of_the_log() -> TestResult {
    const TOKEN: &str = "an-access-token-that-no-log-may-have";
    let log = Log::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_max_level(tracing::Level::DEBUG)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    for (status, content_type) in [
        (StatusCode::OK, "application/json"),
        (StatusCode::OK, "text/html"),
        (StatusCode::BAD_REQUEST, "application/json"),
    ] {
        let body = format!("access_token={TOKEN}");
        let peer = odd_peer(json!({}), (status, content_type, body)).await?;
        let routes = routes(&peer.issuer)?;
        let (address, cookie) = begin(&routes).await?;
        let callback = format!(
            "/sign-in/callback?code=a-code&state={}",
            state_of(&address)?
        );
        let answer = open(&routes, &callback, &cookie).await?;
        assert_failed(&answer, "provider", PAGE)?;
        assert_eq!(peer.forms.lock().unwrap().len(), 1);
    }
    let log = log.text();
    assert!(log.contains("token_answer_is_not_usable"), "{log}");
    assert!(!log.contains(TOKEN), "{log}");
    let as_bytes = format!("{:?}", TOKEN.as_bytes());
    assert!(!log.contains(as_bytes.trim_matches(['[', ']'])), "{log}");
    Ok(())
}

#[tokio::test]
async fn an_error_of_the_provider_has_a_known_word_in_the_log() -> TestResult {
    let log = Log::default();
    let _guard = tracing::subscriber::set_default(log.subscriber());
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    for (error, reason, cause) in [
        ("access_denied", "cancelled", "access_denied"),
        ("login_required", "provider", "login_required"),
        ("text-of-the-provider", "provider", "other"),
    ] {
        let (address, cookie) = begin(&routes).await?;
        let state = state_of(&address)?;
        // The error comes before the code, so the code is not used.
        let callback = format!("/sign-in/callback?error={error}&code=a-code&state={state}");
        let answer = open(&routes, &callback, &cookie).await?;
        assert_failed(&answer, reason, PAGE)?;
        let expected = format!("reason=\"{reason}\" cause=\"{cause}\"");
        assert!(log.text().contains(&expected), "{}", log.text());
    }
    assert!(!log.text().contains("text-of-the-provider"));
    assert_eq!(peer.token_requests(), 0);
    assert_eq!(peer.metadata_requests(), 3, "only the three starts");
    Ok(())
}

#[tokio::test]
async fn a_return_that_is_not_the_one_of_this_browser_is_refused() -> TestResult {
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    let (_, cookie) = begin(&routes).await?;
    for query in [
        "code=a-code&state=another-state",
        "error=access_denied&state=another-state",
        "code=a-code",
    ] {
        let path = format!("/sign-in/callback?{query}");
        let answer = open(&routes, &path, &cookie).await?;
        let expected = format!("/sign-in-failed?reason=expired&return_to={PAGE}");
        assert_eq!(header(&answer, LOCATION)?, expected, "{query}");
        assert_eq!(header(&answer, CACHE_CONTROL)?, "no-store", "{query}");
        let changes = answer.headers().get(SET_COOKIE);
        assert_eq!(changes, None, "the sign-in cookie stays: {query}");
        let without_cookie = open(&routes, &path, "").await?;
        assert_failed(&without_cookie, "expired", "%2F")?;
    }
    assert_eq!(peer.metadata_requests(), 1, "only the start");
    Ok(())
}

#[tokio::test]
async fn a_changed_cookie_cannot_send_the_browser_to_another_site() -> TestResult {
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    let (address, cookie) = begin(&routes).await?;
    let (rest, _) = cookie.rsplit_once('.').ok_or("no return path")?;
    let changed = format!("{rest}.{}", URL_SAFE_NO_PAD.encode("//evil.example"));
    let callback = format!(
        "/sign-in/callback?error=access_denied&state={}",
        state_of(&address)?
    );
    let answer = open(&routes, &callback, &changed).await?;
    assert_failed(&answer, "cancelled", "%2F")
}

#[tokio::test]
async fn without_the_database_a_good_token_gives_no_session() -> TestResult {
    let log = Log::default();
    let _guard = tracing::subscriber::set_default(log.subscriber());
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    let (address, cookie) = begin(&routes).await?;
    let callback = Url::parse(&peer.approve(address.as_str(), ADA, Token::Good)?)?;
    let path = format!("{}?{}", callback.path(), callback.query().unwrap_or(""));
    let answer = open(&routes, &path, &cookie).await?;
    assert_failed(&answer, "server", PAGE)?;
    assert_eq!(peer.tokens_given(), 1);
    let log = log.text();
    let expected = "reason=\"server\" cause=\"no answer in time\"";
    assert!(log.contains(expected), "{log}");
    for secret in peer.secrets() {
        assert!(!log.contains(&secret), "{log}");
    }
    Ok(())
}

#[tokio::test]
async fn a_provider_that_is_away_at_the_start_shows_the_failure_page() -> TestResult {
    let routes = routes("http://127.0.0.1:1")?;
    let answer = open(&routes, "/sign-in?return_to=//evil.example", "").await?;
    assert_failed(&answer, "provider", "%2F")
}
