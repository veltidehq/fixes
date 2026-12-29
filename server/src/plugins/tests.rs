//! Proves what the server accepts as a Signal, that a refusal keeps the text to itself, and what the sandbox does.

mod accepted;
mod limits;
mod log;
mod refusals;
mod samples;
mod sandbox;
mod schema;

use serde_json::{Value, json};

use super::{Refusal, Signal, SignalFormat};

fn smallest() -> Value {
    json!({"format_version": "1.0", "key": "42", "title": "CSV export returns 500"})
}

/// The smallest Signal with one more field, or with another value for one.
fn with(field: &str, value: Value) -> Value {
    let mut signal = smallest();
    signal[field] = value;
    signal
}

const TIMES: [&str; 4] = [
    "started_at",
    "occurred_at",
    "ended_at",
    "history/0/occurred_at",
];

/// The smallest Signal with a value at this place. A `0` in the place is the first entry of a list.
fn at(place: &str, value: Value) -> Value {
    let (field, inner) = place.split_once('/').unwrap_or((place, ""));
    let nested = inner.rsplit('/').filter(|name| !name.is_empty());
    let value = nested.fold(value, |value, name| match name {
        "0" => json!([value]),
        "value" => json!({"name": "a", "value": value}),
        "url" | "query" => json!({"id": "7", name: value}),
        "first_line" => json!({"lines": [], name: value}),
        _ => json!({name: value}),
    });
    with(field, value)
}

fn read(signal: &Value) -> Result<Signal, Refusal> {
    let text = serde_json::to_vec(signal).unwrap();
    SignalFormat::new().unwrap().read(&text)
}

#[track_caller]
fn assert_accepted(signal: &Value) {
    match read(signal) {
        Ok(accepted) => assert!(accepted.content() == signal, "the content changed"),
        Err(refusal) => panic!("refused: {refusal}"),
    }
}

#[track_caller]
fn assert_refused(signal: &Value, place: &str, rule: &str) {
    let expected = Refusal::DoesNotMatch {
        place: place.to_owned(),
        rule: rule.to_owned(),
    };
    assert_eq!(read(signal).err(), Some(expected));
}
