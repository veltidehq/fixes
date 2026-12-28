//! What the log says about a failure, and what it never has.

use tracing_subscriber::util::SubscriberInitExt;

use super::*;
use crate::access::{api_routes, require_session};

/// Reads each log line of this test, also the ones of the libraries.
pub fn log_everything(log: &Log) -> tracing::subscriber::DefaultGuard {
    // NOTE: this `set_default` also takes the lines of the crate `log`, as `init` in `main.rs` does.
    tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish()
        .set_default()
}

/// The text of an error of PostgreSQL can have data of a person, so only a fixed text or a code goes to the log.
#[test]
fn a_database_error_keeps_its_text_for_itself() {
    let error = Error::from(sqlx::Error::Protocol("subject-of-ada".to_owned()));
    assert_eq!(error.to_string(), "server: the connection failed");
}

#[tokio::test]
async fn a_token_answer_with_an_error_stays_out_of_the_log() -> TestResult {
    const TOKEN: &str = "an-access-token-that-no-log-may-have";
    let log = Log::default();
    let _guard = log_everything(&log);
    let not_json = format!("access_token={TOKEN}");
    let unknown_code = json!({"error": TOKEN, "error_description": TOKEN}).to_string();
    for (row, (status, content_type, body, cause)) in [
        (
            StatusCode::OK,
            "application/json",
            &not_json,
            "token_answer_is_not_usable",
        ),
        (
            StatusCode::OK,
            "text/html",
            &not_json,
            "token_answer_is_not_usable",
        ),
        (
            StatusCode::BAD_REQUEST,
            "application/json",
            &not_json,
            "token_answer_is_not_usable",
        ),
        (
            StatusCode::BAD_REQUEST,
            "application/json",
            &unknown_code,
            "other",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let peer = odd_peer(json!({}), (status, content_type, body.clone())).await?;
        let routes = routes(&peer.issuer)?;
        let (address, cookie) = begin(&routes).await?;
        let state = state_of(&address)?;
        let callback = format!("/sign-in/callback?code=a-code&state={state}");
        let answer = open(&routes, &callback, &cookie).await?;
        assert_failed(&answer, "provider", PAGE)?;
        assert_eq!(peer.forms.lock().unwrap().len(), 1);
        let text = log.text();
        let causes: Vec<_> = text
            .lines()
            .filter(|line| line.contains("cause="))
            .collect();
        assert_eq!(
            causes.len(),
            row + 1,
            "each answer writes one cause: {causes:?}"
        );
        assert!(causes[row].contains(cause), "{cause}: {causes:?}");
    }
    let log = log.text();
    assert!(!log.contains(TOKEN), "{log}");
    let as_bytes = format!("{:?}", TOKEN.as_bytes());
    assert!(!log.contains(as_bytes.trim_matches(['[', ']'])), "{log}");
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn the_secret_of_a_session_stays_out_of_the_log() -> TestResult {
    const SECRET: &str = "a-session-secret-that-no-log-may-have";
    let log = Log::default();
    let _guard = log_everything(&log);
    let pool = PgPool::connect_lazy("postgres://fixes@127.0.0.1:1/fixes")?;
    let access = Access::new(pool, settings("https://accounts.example")?)?;
    let session = axum::middleware::from_fn_with_state(access.clone(), require_session);
    let routes = api_routes().route_layer(session).with_state(access);
    let cookie = format!("__Host-fixes-session={SECRET}");
    let answer = open(&routes, "/people/me", &cookie).await?;
    assert_eq!(answer.status(), StatusCode::SERVICE_UNAVAILABLE);
    let log = log.text();
    assert!(log.contains("a request to the API failed"), "{log}");
    assert!(log.contains("server: no answer in time"), "{log}");
    assert!(!log.contains(SECRET), "{log}");
    Ok(())
}

/// Anybody can cause the first two at any time, so an operator who watches the warnings must not see them.
#[tokio::test]
async fn only_a_failure_that_an_operator_can_repair_is_a_warning() -> TestResult {
    let peer = Peer::start().await?;
    let routes = routes(peer.issuer())?;
    for (error, reason, level) in [
        (None, "expired", "INFO"),
        (Some("access_denied"), "cancelled", "INFO"),
        (Some("server_error"), "provider", "WARN"),
        // The provider gives a token of another sign-in in place of an error.
        (Some(""), "refused", "WARN"),
    ] {
        let (address, cookie) = begin(&routes).await?;
        let log = Log::default();
        let _guard = tracing::subscriber::set_default(log.subscriber());
        match error {
            None => open(&routes, "/sign-in/callback?code=x&state=x", "").await?,
            Some("") => {
                let callback = peer.approve(address.as_str(), ADA, Token::WrongNonce)?;
                let callback = Url::parse(&callback)?;
                let query = callback.query().ok_or("no query")?;
                open(&routes, &format!("/sign-in/callback?{query}"), &cookie).await?
            }
            Some(error) => {
                let state = state_of(&address)?;
                let callback = format!("/sign-in/callback?error={error}&state={state}");
                open(&routes, &callback, &cookie).await?
            }
        };
        let text = log.text();
        let line = text.lines().find(|line| line.contains("a sign-in failed"));
        let line = line.ok_or("no line")?;
        assert!(line.contains(&format!("reason=\"{reason}\"")), "{line}");
        assert!(line.contains(level), "{level}: {line}");
    }
    Ok(())
}
