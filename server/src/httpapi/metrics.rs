//! The counts for Prometheus, on a port of their own. A label has only fixed values, so no count names a person.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::get;
use tracing::level_filters::LevelFilter;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

const FORMAT: &str = "text/plain; version=0.0.4";
/// The label of a path without a template and of an unknown method, because a request chooses both.
const OTHER: &str = "other";
const METHODS: [&str; 9] = [
    "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "CONNECT", "TRACE",
];
/// The start of the target of each log line that Fixes itself writes.
const FIXES: &str = env!("CARGO_CRATE_NAME");

/// `main.rs` makes one, and each clone has the same counts.
#[derive(Clone, Default)]
pub struct Counts(Arc<Numbers>);

#[derive(Default)]
struct Numbers {
    requests: Mutex<BTreeMap<Answer, u64>>,
    errors: AtomicU64,
    warnings: AtomicU64,
}

/// The labels of one count of requests.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Answer {
    route: String,
    method: &'static str,
    status: u16,
}

impl Counts {
    /// The routes of the metrics port. It has no sign-in, so it gives nothing else.
    pub fn routes(self) -> Router {
        let answer = async |State(counts): State<Self>| ([(CONTENT_TYPE, FORMAT)], counts.text());
        Router::new()
            .route("/metrics", get(answer))
            .with_state(self)
    }

    /// The text format of Prometheus. No label needs an escape, because each value is a word of Fixes.
    fn text(&self) -> String {
        let mut text = head("fixes_http_requests_total", "Answers on the main port.");
        let requests = self.0.requests.lock();
        for (answer, count) in &*requests.unwrap_or_else(PoisonError::into_inner) {
            let Answer {
                route,
                method,
                status,
            } = answer;
            text += &format!(
                "fixes_http_requests_total{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}} {count}\n"
            );
        }
        text += &head("fixes_jobs_total", "Jobs that ended.");
        // TODO: Story 2.8 brings the first jobs and counts them here.
        for result in ["completed", "failed"] {
            text += &format!("fixes_jobs_total{{result=\"{result}\"}} 0\n");
        }
        text += &head("fixes_errors_total", "Errors and warnings of Fixes itself.");
        for (level, count) in [("error", &self.0.errors), ("warn", &self.0.warnings)] {
            let count = count.load(Ordering::Relaxed);
            text += &format!("fixes_errors_total{{level=\"{level}\"}} {count}\n");
        }
        text
    }
}

fn head(name: &str, help: &str) -> String {
    format!("# HELP {name} {help}\n# TYPE {name} counter\n")
}

/// Counts each answer of the main port. It is the outer layer, so it sees also what the checks refuse.
pub async fn count_answer(State(counts): State<Counts>, request: Request, next: Next) -> Response {
    let known = METHODS
        .into_iter()
        .find(|known| *known == request.method().as_str());
    let route = request.extensions().get::<MatchedPath>();
    let route = route.map_or(OTHER, MatchedPath::as_str).to_owned();
    let response = next.run(request).await;
    let answer = Answer {
        route,
        method: known.unwrap_or(OTHER),
        status: response.status().as_u16(),
    };
    let requests = counts.0.requests.lock();
    *requests
        .unwrap_or_else(PoisonError::into_inner)
        .entry(answer)
        .or_default() += 1;
    response
}

/// Counts the errors and warnings of the log, also those that `RUST_LOG` hides.
/// NOTE: never give this layer a filter of its own: with two filters, the log loses lines after a database query.
impl<S: Subscriber> Layer<S> for Counts {
    /// Without it, the log would ask for each trace line of the libraries.
    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::WARN)
    }

    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let line = event.metadata();
        if line.target().split("::").next() != Some(FIXES) {
            return;
        }
        let count = match *line.level() {
            Level::ERROR => &self.0.errors,
            Level::WARN => &self.0.warnings,
            _ => return,
        };
        count.fetch_add(1, Ordering::Relaxed);
    }
}
