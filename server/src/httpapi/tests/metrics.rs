//! The counts for Prometheus: what each one counts, and that no label has a value of a request.

use axum::http::header::CONTENT_TYPE;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{EnvFilter, Layer};

use super::contract::PERSON;
use super::*;
use crate::access::Log;

async fn text(counts: &Counts) -> String {
    let request = Request::get("/metrics").body(Body::empty()).unwrap();
    let answer = counts.clone().routes().oneshot(request).await.unwrap();
    assert_eq!(answer.headers()[CONTENT_TYPE], "text/plain; version=0.0.4");
    let (status, text) = read(answer).await;
    assert_eq!(status, StatusCode::OK);
    text
}

/// The lines of one count, without the lines that describe it.
fn lines<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines().filter(|line| line.starts_with(name)).collect()
}

/// The clock of this test jumps to the next limit, because a request with a session asks the database.
#[tokio::test(start_paused = true)]
async fn each_answer_is_counted_once_and_only_with_fixed_labels() {
    let person = format!("/api/v1/people/{PERSON}?word=a-private-word");
    let cookie = Some("__Host-fixes-session=a-private-session");
    let purge = Method::from_bytes(b"PURGE").unwrap();
    let requests = [
        (Method::PATCH, person.as_str(), None),
        (Method::PATCH, person.as_str(), None),
        (Method::PATCH, person.as_str(), cookie),
        (Method::GET, "/healthz", None),
        (Method::HEAD, "/healthz", None),
        (Method::GET, "/projects/a-private-project", None),
        (Method::GET, "/metrics", None),
        (Method::GET, "/_app/a-private-file.js", None),
        (Method::GET, "/api/v1/a-private-path", None),
        (purge, "/projects/a-private-project", None),
    ];
    let counts = Counts::default();
    for (method, path, cookie) in requests {
        let request = api_request(method, path, &[FIXES], cookie);
        send_counted("metrics", 1, true, request, &counts).await;
    }
    let text = text(&counts).await;
    assert_eq!(
        lines(&text, "fixes_http_requests_total"),
        [
            r#"fixes_http_requests_total{method="PATCH",route="/api/v1/people/{person_id}",status="401"} 2"#,
            r#"fixes_http_requests_total{method="PATCH",route="/api/v1/people/{person_id}",status="503"} 1"#,
            r#"fixes_http_requests_total{method="GET",route="/healthz",status="200"} 1"#,
            r#"fixes_http_requests_total{method="HEAD",route="/healthz",status="200"} 1"#,
            r#"fixes_http_requests_total{method="GET",route="other",status="200"} 2"#,
            r#"fixes_http_requests_total{method="GET",route="other",status="404"} 2"#,
            r#"fixes_http_requests_total{method="other",route="other",status="405"} 1"#,
        ]
    );
    for private in ["a-private", PERSON, "PURGE", "word"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
    assert_eq!(self::text(&counts).await, text, "a scrape counts itself");
}

#[tokio::test]
async fn each_known_method_has_a_count_of_its_own() {
    let methods = [
        "CONNECT", "DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT", "TRACE",
    ];
    let counts = Counts::default();
    for method in methods {
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        let request = api_request(method, "/api/v1/a-private-path", &[FIXES], None);
        send_counted("methods", 1, true, request, &counts).await;
    }
    let text = text(&counts).await;
    for method in methods {
        assert!(
            text.contains(&format!(r#"{{method="{method}","#)),
            "{method}: {text}"
        );
    }
    // The format asks for a line feed after each line, also the last one.
    assert!(text.ends_with('\n'), "{text}");
}

#[tokio::test]
async fn the_jobs_and_the_errors_are_there_before_the_first_one() {
    let text = text(&Counts::default()).await;
    assert_eq!(
        lines(&text, "fixes_"),
        [
            r#"fixes_jobs_total{result="completed"} 0"#,
            r#"fixes_jobs_total{result="failed"} 0"#,
            r#"fixes_errors_total{level="error"} 0"#,
            r#"fixes_errors_total{level="warn"} 0"#,
        ]
    );
    assert_eq!(
        lines(&text, "# TYPE"),
        [
            "# TYPE fixes_http_requests_total counter",
            "# TYPE fixes_jobs_total counter",
            "# TYPE fixes_errors_total counter",
        ]
    );
}

#[tokio::test]
async fn an_error_and_a_warning_of_fixes_are_counted_also_when_the_log_hides_them() {
    let (counts, log) = (Counts::default(), Log::default());
    let shown = tracing_subscriber::fmt::layer().with_writer(log.clone());
    let subscriber = tracing_subscriber::registry()
        .with(shown.with_filter(EnvFilter::new("error")))
        .with(counts.clone());
    tracing::subscriber::with_default(subscriber, || {
        tracing::error!("an error of Fixes");
        tracing::warn!("a warning of Fixes");
        tracing::warn!("a warning of Fixes");
        tracing::info!("a line of Fixes");
        tracing::error!(target: "sqlx::query", "an error of a library");
        tracing::warn!(target: "fixes_server_of_another", "a warning of another program");
    });
    let text = text(&counts).await;
    assert_eq!(
        lines(&text, "fixes_errors_total"),
        [
            r#"fixes_errors_total{level="error"} 1"#,
            r#"fixes_errors_total{level="warn"} 2"#,
        ]
    );
    let log = log.text();
    assert!(log.contains("an error of Fixes") && !log.contains("a warning"));
}

#[tokio::test]
async fn the_metrics_port_has_nothing_but_the_counts() {
    for path in ["/", "/healthz", "/readyz", "/metrics/", ME] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let answer = Counts::default().routes().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::NOT_FOUND, "{path}");
    }
    let post = Request::post("/metrics").body(Body::empty()).unwrap();
    let answer = Counts::default().routes().oneshot(post).await.unwrap();
    assert_eq!(answer.status(), StatusCode::METHOD_NOT_ALLOWED);
}
