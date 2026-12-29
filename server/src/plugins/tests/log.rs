//! Proves that each refusal writes its reason to the log, and nothing of the text.

use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tracing_subscriber::util::SubscriberInitExt;

use super::{SignalFormat, smallest, with};

pub const SECRET: &str = "hunter2-hunter2";

/// NOTE: `github` has one too, because a module may not call the tests of another one.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    /// Each level of each library, because a library can log what it checks.
    pub fn everything(&self) -> tracing::subscriber::DefaultGuard {
        self.up_to(tracing::Level::TRACE)
    }

    pub fn up_to(&self, level: tracing::Level) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(level)
            .with_ansi(false)
            .finish()
            .set_default()
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Log {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(text);
        Ok(text.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Reads a text that has the secret, and gives the log of it.
fn log_of(text: &[u8]) -> String {
    let format = SignalFormat::new().unwrap();
    let log = Log::default();
    let guard = log.everything();
    let is_refused = format.read(text).is_err();
    drop(guard);
    assert!(is_refused);
    log.text()
}

#[test]
fn a_refusal_logs_its_reason_and_nothing_of_the_text() {
    let mut too_large = with("text", json!(SECRET)).to_string().into_bytes();
    too_large.resize(1_048_577, b' ');
    let deep = with("errors", json!([{"type": SECRET, SECRET: SECRET}]));
    let cases = [
        (too_large, "1048577 bytes, but the limit is 1048576"),
        (
            format!("{{\"{SECRET}\": {SECRET}").into_bytes(),
            "no JSON at line 1, column 21",
        ),
        (
            with(SECRET, json!(SECRET)).to_string().into_bytes(),
            "\"\" does not match the rule additionalProperties",
        ),
        (
            deep.to_string().into_bytes(),
            "\"/errors/0\" does not match the rule additionalProperties",
        ),
        (
            with("url", json!(format!("https://a:{SECRET}@example.com")))
                .to_string()
                .into_bytes(),
            "\"/url\" does not match the rule pattern",
        ),
        (
            with("state", json!(SECRET)).to_string().into_bytes(),
            "\"/state\" does not match the rule enum",
        ),
    ];
    for (position, (text, reason)) in cases.into_iter().enumerate() {
        let log = log_of(&text);
        // The messages give only the position, because CodeQL refuses a secret in the output of a test too.
        assert!(!log.contains(SECRET), "the log of case {position} has text");
        assert_eq!(log.matches("WARN").count(), 1, "case {position}");
        assert!(
            log.contains(reason),
            "the log of case {position} has no reason"
        );
    }
}

#[test]
fn a_signal_that_matches_logs_no_warning() {
    let format = SignalFormat::new().unwrap();
    let log = Log::default();
    let _guard = log.everything();
    assert!(format.read(smallest().to_string().as_bytes()).is_ok());
    assert!(!log.text().contains("WARN"));
}
