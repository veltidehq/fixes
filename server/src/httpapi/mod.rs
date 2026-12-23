//! The HTTP routes: health, readiness and the web interface.

use std::path::Path;
use std::time::Duration;

use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use sqlx::{ConnectOptions, PgPool};
use tokio::time::timeout;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeader;

// Together well below 3 s, the longest time that a readiness request may take.
const READY_LIMIT: Duration = Duration::from_secs(1);
const CAUSE_LIMIT: Duration = Duration::from_millis(500);

#[derive(Debug)]
enum Error {
    NotReady,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::NotReady => (
                StatusCode::SERVICE_UNAVAILABLE,
                "not_ready",
                "The database does not answer.",
            ),
        };
        let body = json!({"error": {"code": code, "message": message, "details": {}}});
        (status, Json(body)).into_response()
    }
}

pub fn router(pool: PgPool, web: &Path) -> Router {
    let assets = ServeDir::new(web.join("_app")).append_index_html_on_directories(false);
    let page = ServeDir::new(web).fallback(ServeFile::new(web.join("index.html")));
    // The browser asks each time, so that it does not show an old page after an upgrade.
    let no_cache = HeaderValue::from_static("no-cache");
    let page = SetResponseHeader::overriding(page, CACHE_CONTROL, no_cache);
    Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        // A page from before an upgrade asks for old assets: it needs a 404, not HTML in place of a script.
        .nest_service("/_app", assets)
        .fallback_service(page)
        .with_state(pool)
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn readyz(State(pool): State<PgPool>) -> Result<Json<Value>, Error> {
    let answer = timeout(READY_LIMIT, sqlx::query("SELECT 1").execute(&pool)).await;
    if let Ok(Ok(_)) = answer {
        return Ok(Json(json!({"status": "ready"})));
    }
    let cause = cause(&pool).await;
    tracing::warn!(cause, "the database does not answer");
    Err(Error::NotReady)
}

/// Asks with a direct connection, because the pool reports each failed connection as a timeout.
async fn cause(pool: &PgPool) -> String {
    match timeout(CAUSE_LIMIT, pool.connect_options().connect()).await {
        Ok(Ok(_)) => "the connection pool gave no answer, but a new connection works".to_owned(),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "no answer to a new connection".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use std::time::Instant;
    use tokio::net::TcpListener;
    use tower::ServiceExt;

    /// A web folder of its own for each test, and a database at `port` of this machine.
    async fn respond(test: &str, port: u16, path: &str) -> Response {
        let web = std::env::temp_dir().join(format!("fixes-httpapi-{}-{test}", std::process::id()));
        std::fs::create_dir_all(web.join("_app")).unwrap();
        std::fs::write(web.join("index.html"), "<h1>Fixes</h1>").unwrap();
        std::fs::write(web.join("_app/start.js"), "start()").unwrap();

        let url = format!("postgres://fixes:hidden@127.0.0.1:{port}/fixes");
        let router = router(PgPool::connect_lazy(&url).unwrap(), &web);
        let request = Request::get(path).body(Body::empty()).unwrap();
        let response = router.oneshot(request).await.unwrap();
        std::fs::remove_dir_all(web).unwrap();
        response
    }

    async fn ask(test: &str, port: u16, path: &str) -> (StatusCode, String) {
        let response = respond(test, port, path).await;
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    fn assert_not_ready((status, body): (StatusCode, String)) {
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["error"]["code"], "not_ready");
        assert_eq!(body["error"]["message"], "The database does not answer.");
        assert_eq!(
            body["error"]["details"],
            json!({}),
            "the cause is for the log"
        );
    }

    #[tokio::test]
    async fn healthz_answers_without_the_database() {
        let (status, _) = ask("healthz", 1, "/healthz").await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn readyz_refuses_when_the_database_is_down() {
        assert_not_ready(ask("down", 1, "/readyz").await);
    }

    #[tokio::test]
    async fn readyz_refuses_in_time_when_the_database_is_silent() {
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let start = Instant::now();
        assert_not_ready(ask("silent", silent.local_addr().unwrap().port(), "/readyz").await);
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn root_and_client_routes_give_the_web_interface() {
        for (test, path) in [("root", "/"), ("client-route", "/projects/x")] {
            let (status, body) = ask(test, 1, path).await;
            assert_eq!((status, body.as_str()), (StatusCode::OK, "<h1>Fixes</h1>"));
        }
    }

    #[tokio::test]
    async fn the_browser_checks_the_page_each_time() {
        for (test, path) in [("cache-root", "/"), ("cache-route", "/projects/x")] {
            assert_eq!(
                respond(test, 1, path).await.headers()[CACHE_CONTROL],
                "no-cache"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_asset_is_not_the_web_interface() {
        let (status, body) = ask("asset", 1, "/_app/start.js").await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "start()"));
        let (status, body) = ask("old-asset", 1, "/_app/old.js").await;
        assert_eq!((status, body.as_str()), (StatusCode::NOT_FOUND, ""));
    }
}
