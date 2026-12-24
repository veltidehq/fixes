//! What the log says about a failure, and what it never has.

use super::*;
use crate::access::{api_routes, require_session};

/// Reads each log line of this test, also the ones of the libraries.
fn log_everything(log: &Log) -> tracing::subscriber::DefaultGuard {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_max_level(tracing::Level::DEBUG)
        .with_ansi(false)
        .finish();
    tracing::subscriber::set_default(subscriber)
}

#[tokio::test]
async fn a_token_answer_with_an_error_stays_out_of_the_log() -> TestResult {
    const TOKEN: &str = "an-access-token-that-no-log-may-have";
    let log = Log::default();
    let _guard = log_everything(&log);
    let not_json = format!("access_token={TOKEN}");
    let unknown_code = json!({"error": TOKEN, "error_description": TOKEN}).to_string();
    for (status, content_type, body, cause) in [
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
    ] {
        let peer = odd_peer(json!({}), (status, content_type, body.clone())).await?;
        let routes = routes(&peer.issuer)?;
        let (address, cookie) = begin(&routes).await?;
        let state = state_of(&address)?;
        let callback = format!("/sign-in/callback?code=a-code&state={state}");
        let answer = open(&routes, &callback, &cookie).await?;
        assert_failed(&answer, "provider", PAGE)?;
        assert_eq!(peer.forms.lock().unwrap().len(), 1);
        let text = log.text();
        let last = text.lines().rfind(|line| line.contains("cause="));
        let last = last.unwrap_or_default();
        assert!(last.contains(cause), "{cause}: {last}");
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
