//! The sign-in with the test provider and without a database. Where a sign-in would be saved, it ends in `server`.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::Form;
use axum::http::header::{CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rustls::pki_types::PrivatePkcs8KeyDer;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;
use url::Url;

use super::cookies::Attempt;
use super::identity_provider::{CLIENT_ID, CLIENT_SECRET, Person, Provider as Peer, Token};
use super::provider::Provider;
use super::{Access, Error, Settings};

type TestResult<T = ()> = Result<T, Box<dyn StdError>>;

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
    let failure = tokio::time::timeout(limit, start_failure(&issuer)).await??;
    assert_eq!(failure, "provider: no_answer_in_time");
    Ok(())
}

#[tokio::test]
async fn an_https_provider_gets_tls_from_the_first_byte() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("https://localhost:{}", listener.local_addr()?.port());
    let first_byte = async {
        let (mut stream, _) = listener.accept().await?;
        let first_byte = stream.read_u8().await?;
        stream.write_all(b"this is not TLS").await?;
        std::io::Result::Ok(first_byte)
    };
    let (failure, first_byte) = tokio::join!(start_failure(&issuer), first_byte);
    assert_eq!(first_byte?, 0x16, "a TLS handshake");
    assert_eq!(failure?, "provider: certificate_or_tls");
    Ok(())
}

/// A TLS server with a certificate that it signed itself. Says if the client accepted the certificate.
#[tokio::test]
async fn a_certificate_that_nobody_trusts_stops_the_sign_in() -> TestResult {
    let own = rcgen::generate_simple_self_signed(["localhost".to_owned()])?;
    let key = PrivatePkcs8KeyDer::from(own.signing_key.serialize_der());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![own.cert.der().clone()], key.into())?;
    let mut tls = rustls::ServerConnection::new(Arc::new(server))?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let issuer = format!("https://localhost:{}", listener.local_addr()?.port());
    // A task, so that a client that never connects does not keep the test open.
    let accepted = tokio::spawn(async move {
        let (stream, _) = listener.accept().await?;
        let mut stream = stream.into_std()?;
        stream.set_nonblocking(false)?;
        let handshake = move || {
            while tls.is_handshaking() {
                if tls.complete_io(&mut stream).is_err() {
                    return false;
                }
            }
            true
        };
        let accepted = tokio::task::spawn_blocking(handshake).await;
        accepted.map_err(std::io::Error::other)
    });
    assert_eq!(
        start_failure(&issuer).await?,
        "provider: certificate_or_tls"
    );
    assert!(!accepted.await??, "the client accepted the certificate");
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
struct Log(Arc<Mutex<Vec<u8>>>);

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
    fn text(&self) -> String {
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
    let start = open(routes, "/sign-in?return_to=/projects", "").await?;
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
    let expected = format!("/sign-in-failed?reason={reason}&return_to={return_to}");
    assert_eq!(header(answer, LOCATION)?, expected);
    let cookie = header(answer, SET_COOKIE)?;
    assert!(cookie.starts_with("__Host-fixes-sign-in=;"), "{cookie}");
    assert!(cookie.ends_with("Max-Age=0"), "{cookie}");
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
        assert_failed(&answer, "provider", "%2Fprojects")?;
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
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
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
        assert_failed(&answer, reason, "%2Fprojects")?;
        let expected = format!("reason=\"{reason}\" cause=\"{cause}\"");
        assert!(log.text().contains(&expected), "{}", log.text());
    }
    assert!(!log.text().contains("text-of-the-provider"));
    assert_eq!(peer.token_requests(), 0);
    assert_eq!(peer.metadata_requests(), 3, "only the three starts");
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
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    let (address, cookie) = begin(&routes).await?;
    let callback = Url::parse(&peer.approve(address.as_str(), ADA, Token::Good)?)?;
    let path = format!("{}?{}", callback.path(), callback.query().unwrap_or(""));
    let answer = open(&routes, &path, &cookie).await?;
    assert_failed(&answer, "server", "%2Fprojects")?;
    assert_eq!(peer.tokens_given(), 1);
    let log = log.text();
    assert!(log.contains("reason=\"server\" cause="), "{log}");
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
