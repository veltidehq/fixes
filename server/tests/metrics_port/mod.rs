//! The metrics port with the real program: Prometheus reads the counts there, and no count names a person or a path.

use std::collections::BTreeMap;
use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use jiff::Timestamp;
use serde_json::Value;

use crate::identity_provider::Token;
use crate::people_access::{GRACE, PEOPLE_LIST, change_role, end, signed_in};
use crate::running_fixes::{Browser, Fixes, free_address};
use crate::{ADA, Install, TestResult, failure, install};

const SETTING: &str = "FIXES_METRICS_LISTEN";
const REQUESTS: &str = "fixes_http_requests_total";
const JOBS: &str = "fixes_jobs_total";
const ERRORS: &str = "fixes_errors_total";
const PERSON_ROUTE: &str = "/api/v1/people/{person_id}";
/// Anybody can send it, so its line in the log is no warning.
const RETURN_WITHOUT_SIGN_IN: &str = "/sign-in/callback?code=a-code&state=a-state";
const METHODS: [&str; 10] = [
    "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "CONNECT", "TRACE", "other",
];

/// One line of the text for Prometheus: the name, the labels and the count.
pub type Sample = (String, BTreeMap<String, String>, u64);

/// Reads `name{label="value",other="value"} 3`. A line of another form fails the test.
fn samples(text: &str) -> TestResult<Vec<Sample>> {
    let lines = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    lines
        .map(|line| {
            let (series, count) = line.rsplit_once(' ').ok_or("a line without a count")?;
            let (name, labels) = series.split_once('{').unwrap_or((series, "}"));
            let labels = labels.strip_suffix('}').ok_or("labels without an end")?;
            let mut read = BTreeMap::new();
            for label in labels.split("\",").filter(|label| !label.is_empty()) {
                let (key, value) = label.split_once("=\"").ok_or("a label without a value")?;
                read.insert(key.to_owned(), value.trim_end_matches('"').to_owned());
            }
            Ok((name.to_owned(), read, count.parse()?))
        })
        .collect()
}

/// The count of one series. `None` when the text does not have the series.
fn count(samples: &[Sample], name: &str, labels: &[(&str, &str)]) -> Option<u64> {
    let labels: BTreeMap<_, _> = labels
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let mut found = samples
        .iter()
        .filter(|one| one.0 == name && one.1 == labels);
    found.next().map(|one| one.2)
}

fn requests(samples: &[Sample], method: &str, route: &str, status: &str) -> u64 {
    let labels = [("method", method), ("route", route), ("status", status)];
    count(samples, REQUESTS, &labels).unwrap_or(0)
}

/// Starts the program again with a metrics port. Gives a client for that port.
pub async fn with_metrics(fixes: &mut Fixes, more: &[(&str, &str)]) -> TestResult<Browser> {
    let address = free_address()?;
    let settings = [&[(SETTING, address.as_str())], more].concat();
    fixes.start_again_with(&settings).await?;
    Ok(Browser::at(&format!("http://{address}")))
}

/// What Prometheus reads now, as text and as samples.
pub async fn scrape(prometheus: &mut Browser) -> TestResult<(String, Vec<Sample>)> {
    let answer = prometheus.get("/metrics").await?;
    assert_eq!(answer.status, 200, "{answer:?}");
    let kind = answer.header("content-type").unwrap_or_default();
    assert!(kind.starts_with("text/plain; version=0.0.4"), "{kind}");
    let samples = samples(&answer.body)?;
    Ok((answer.body, samples))
}

#[tokio::test]
async fn container_prometheus_reads_the_counts_only_on_the_metrics_port() -> TestResult {
    let mut fixes = Fixes::start("metrics_port", None).await?;
    let mut prometheus = with_metrics(&mut fixes, &[]).await?;
    let (_, samples) = scrape(&mut prometheus).await?;
    // No job exists before Story 2.8, and the two counts are there with 0.
    for result in ["completed", "failed"] {
        assert_eq!(
            count(&samples, JOBS, &[("result", result)]),
            Some(0),
            "{result}"
        );
    }
    for level in ["error", "warn"] {
        assert_eq!(
            count(&samples, ERRORS, &[("level", level)]),
            Some(0),
            "{level}"
        );
    }
    assert_eq!(
        requests(&samples, "GET", "/readyz", "200"),
        1,
        "the wait for the start"
    );

    for path in [
        "/",
        "/healthz",
        "/readyz",
        "/metrics/x",
        "/api/v1/people/me",
    ] {
        let other = prometheus.get(path).await?;
        assert_eq!(other.status, 404, "{path}: {other:?}");
    }
    // The main port goes through the proxy to everybody, so it has no counts.
    let page = fixes.browser().get("/metrics").await?;
    assert_eq!((page.status, page.body.as_str()), (200, "<h1>Fixes</h1>"));
    fixes.stop().await?;
    Ok(())
}

/// The time of the last log line with this message.
fn time_of(log: &str, message: &str) -> TestResult<Timestamp> {
    let line = log.lines().rfind(|line| line.contains(message));
    let line: Value = serde_json::from_str(line.ok_or(format!("no line: {message}"))?)?;
    Ok(line["timestamp"].as_str().ok_or("no time")?.parse()?)
}

#[tokio::test]
async fn container_a_slow_scrape_does_not_make_the_stop_longer() -> TestResult {
    let mut fixes = Fixes::start("metrics_stop", None).await?;
    let address = free_address()?;
    fixes.start_again_with(&[(SETTING, &address)]).await?;
    let mut scrape = TcpStream::connect(&address)?;
    scrape.write_all(b"GET /metrics HTTP/1.1\r\n")?;

    let log = fixes.stop().await?;
    assert!(!log.contains("a request did not end in time"), "{log}");
    // NOTE: only the times in the log, because `stop` also removes the database, which can take long on a busy machine.
    let begin = time_of(&log, "Fixes got a stop signal")?;
    let took = time_of(&log, "Fixes stopped")?.duration_since(begin);
    assert!(took.unsigned_abs() < Duration::from_secs(5), "{took:?}");
    Ok(())
}

/// A sign-in with a token that Fixes refuses with a warning, and a return that Fixes did not start.
async fn sign_ins_fail(install: &Install) -> TestResult {
    let mut browser = install.fixes.browser();
    let refused = install
        .sign_in(&mut browser, ADA, Token::WrongSignature, "/")
        .await?;
    assert_eq!(failure(&refused)?.0, "refused");
    let expired = install.fixes.browser().get(RETURN_WITHOUT_SIGN_IN).await?;
    assert_eq!(failure(&expired)?.0, "expired");
    Ok(())
}

#[tokio::test]
async fn container_each_answer_is_counted_under_the_template_of_its_route() -> TestResult {
    let mut install = install("metrics_requests", "ada@example.com").await?;
    let mut prometheus = with_metrics(&mut install.fixes, &[]).await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let (_, before) = scrape(&mut prometheus).await?;

    for _ in 0..3 {
        assert_eq!(ada.get("/healthz").await?.status, 200);
    }
    for is_admin in [true, false] {
        assert_eq!(
            change_role(&mut ada, &grace_id, is_admin).await?.status,
            200
        );
    }
    let mut nobody = install.fixes.browser();
    assert_eq!(change_role(&mut nobody, &ada_id, false).await?.status, 401);
    let with_a_query = format!("{PEOPLE_LIST}?cursor=a-private-word-in-a-query");
    assert_eq!(ada.get(&with_a_query).await?.status, 400);
    // A page, a file that is away, and an unknown path below the API have no template.
    assert_eq!(ada.get("/projects/a-private-project").await?.status, 200);
    assert_eq!(ada.get("/_app/a-private-file.js").await?.status, 404);
    assert_eq!(ada.get("/api/v1/a-private-path").await?.status, 404);
    let unknown_method = ada
        .send("PURGE", "/projects/a-private-project", None)
        .await?;
    assert_eq!(unknown_method.status, 405, "{unknown_method:?}");

    let (text, after) = scrape(&mut prometheus).await?;
    let grown = |method: &str, route: &str, status: &str| {
        requests(&after, method, route, status) - requests(&before, method, route, status)
    };
    assert_eq!(grown("GET", "/healthz", "200"), 3);
    assert_eq!(grown("PATCH", PERSON_ROUTE, "200"), 2);
    assert_eq!(grown("PATCH", PERSON_ROUTE, "401"), 1);
    assert_eq!(grown("GET", "/api/v1/people", "400"), 1);
    assert_eq!(grown("GET", "other", "200"), 1);
    assert_eq!(grown("GET", "other", "404"), 2);
    assert_eq!(grown("other", "other", "405"), 1);

    // Only the fixed labels, and no value that a request brought.
    assert!(after.len() >= 11, "{text}");
    for (name, labels, _) in &after {
        let names: Vec<_> = labels.keys().map(String::as_str).collect();
        let expected: &[&str] = match name.as_str() {
            REQUESTS => &["method", "route", "status"],
            JOBS => &["result"],
            ERRORS => &["level"],
            other => return Err(format!("an unknown count: {other}").into()),
        };
        assert_eq!(names, expected, "{name}");
    }
    let of_requests = after.iter().filter(|one| one.0 == REQUESTS);
    for (_, labels, _) in of_requests {
        let (method, route, status) = (&labels["method"], &labels["route"], &labels["status"]);
        assert!(METHODS.contains(&method.as_str()), "{method}");
        let is_template = route == "other" || (route.starts_with('/') && !route.contains('?'));
        assert!(is_template, "{route}");
        let is_status = status.len() == 3 && status.chars().all(|digit| digit.is_ascii_digit());
        assert!(is_status, "{status}");
    }
    let mut private = vec![ada_id, grace_id];
    private.extend(
        ada.cookie_values
            .iter()
            .chain(&grace.cookie_values)
            .cloned(),
    );
    for person in [ADA, GRACE] {
        let words = [Some(person.subject), person.email, person.name];
        private.extend(words.into_iter().flatten().map(str::to_owned));
    }
    private.extend(["a-private", "PURGE", "127.0.0.1", "cursor"].map(str::to_owned));
    // The message gives only the position, because a cookie value is a secret.
    for (position, word) in private.iter().enumerate() {
        assert!(word.len() >= 5, "private word {position} is too short");
        assert!(
            !text.contains(word.as_str()),
            "the counts have the private word {position}"
        );
    }
    end(install, &[&ada, &grace, &nobody], &[ADA, GRACE]).await
}

#[tokio::test]
async fn container_a_warning_is_counted_also_when_the_log_hides_it() -> TestResult {
    let mut install = install("metrics_warnings", "ada@example.com").await?;
    sign_ins_fail(&install).await?;
    let shown = install.fixes.log_so_far()?;
    assert!(
        shown.contains("a sign-in failed"),
        "the request gives no warning"
    );

    let mut prometheus = with_metrics(&mut install.fixes, &[("RUST_LOG", "error")]).await?;
    let (_, before) = scrape(&mut prometheus).await?;
    for _ in 0..3 {
        sign_ins_fail(&install).await?;
    }
    let (_, after) = scrape(&mut prometheus).await?;
    let warnings = |samples| count(samples, ERRORS, &[("level", "warn")]);
    // Six sign-ins failed, and only the three refused tokens are a warning.
    assert_eq!((warnings(&before), warnings(&after)), (Some(0), Some(3)));
    let errors = count(&after, ERRORS, &[("level", "error")]);
    assert_eq!(errors, Some(0), "a warning is not an error");
    let hidden = &install.fixes.log_so_far()?[shown.len()..];
    assert!(!hidden.contains("a sign-in failed"), "{hidden}");
    install.end(&[]).await
}
