//! The samples of the six tools: each one passes, and loses and invents nothing.

mod mapping;

use std::collections::{BTreeMap, BTreeSet};
use std::slice;

use serde_json::Value;

use super::assert_accepted;
use mapping::Mapping;

macro_rules! sample {
    ($tool:literal) => {
        Sample {
            event: include_str!(concat!(
                "../../../../schemas/signal/v1/samples/",
                $tool,
                "/event.json"
            )),
            signals: include_str!(concat!(
                "../../../../schemas/signal/v1/samples/",
                $tool,
                "/signals.json"
            )),
        }
    };
}

const GITHUB: Sample = sample!("github-issues");
const SENTRY: Sample = sample!("sentry");
const GLITCHTIP: Sample = sample!("glitchtip");
const ALERTMANAGER: Sample = sample!("alertmanager");
const GRAFANA: Sample = sample!("grafana");
const DATADOG: Sample = sample!("datadog");

struct Sample {
    event: &'static str,
    signals: &'static str,
}

impl Sample {
    fn event(&self) -> Value {
        serde_json::from_str(self.event).unwrap()
    }

    fn signals(&self) -> Value {
        serde_json::from_str(self.signals).unwrap()
    }

    /// The key, title and state of each Signal.
    fn summaries(&self) -> Vec<[Option<String>; 3]> {
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let signals = self.signals();
        let signals = signals.as_array().unwrap().iter();
        signals
            .map(|signal| ["key", "title", "state"].map(|field| text(&signal[field])))
            .collect()
    }
}

/// One value of a JSON text.
struct Leaf {
    /// The names on the way to it, without the positions in lists.
    names: Vec<String>,
    text: String,
}

impl Leaf {
    /// Says whether this is its name: `request.method`, or a part of it from the right, as `method`.
    fn has_name(&self, name: &str) -> bool {
        (0..self.names.len()).any(|start| self.names[start..].join(".") == name)
    }
}

/// Each value of a JSON text by its place. A `null` is no value.
fn leaves_of(json: &Value) -> BTreeMap<String, Leaf> {
    let mut leaves = BTreeMap::new();
    add(&mut leaves, json, "", &[]);
    leaves
}

fn add(leaves: &mut BTreeMap<String, Leaf>, json: &Value, place: &str, names: &[String]) {
    match json {
        Value::Null => {}
        Value::Object(fields) => {
            for (name, value) in fields {
                let names = [names, slice::from_ref(name)].concat();
                add(leaves, value, &format!("{place}/{name}"), &names);
            }
        }
        Value::Array(list) => {
            for (position, value) in list.iter().enumerate() {
                let place = format!("{place}/{position}");
                // Sentry sends tags and headers as pairs.
                if let Some([Value::String(name), value]) = value.as_array().map(Vec::as_slice) {
                    add(
                        leaves,
                        value,
                        &place,
                        &[names, slice::from_ref(name)].concat(),
                    );
                } else {
                    add(leaves, value, &place, names);
                }
            }
        }
        Value::String(_) | Value::Bool(_) | Value::Number(_) => {
            let text = json
                .as_str()
                .map_or_else(|| json.to_string(), str::to_owned);
            let names = names.to_vec();
            leaves.insert(place.to_owned(), Leaf { names, text });
        }
    }
}

/// The labels, details and variables with a value: the place, the name and the value of each one.
fn entries_of(signals: &BTreeMap<String, Leaf>) -> Vec<(&str, &str, &str)> {
    let entries = signals.iter().filter_map(|(place, name)| {
        let place = place.strip_suffix("/name")?;
        let value = signals.get(&format!("{place}/value"))?;
        Some((place, name.text.as_str(), value.text.as_str()))
    });
    entries.collect()
}

/// Each value of the event is in the Signals, and the other way round, except the rows of the mapping.
#[track_caller]
fn assert_same_data(sample: &Sample, mapping: &Mapping) {
    let signals = sample.signals();
    for signal in signals.as_array().unwrap() {
        assert_accepted(signal);
    }
    let (event, signals) = (leaves_of(&sample.event()), leaves_of(&signals));
    for (from, to) in mapping.same {
        assert_eq!(event[*from].text, signals[*to].text, "{from} and {to}");
    }

    let entries = entries_of(&signals);
    let is_entry = |leaf: &Leaf| {
        let mut entries = entries.iter();
        entries.any(|(_, name, value)| leaf.text == *value && leaf.has_name(name))
    };
    let mapped: BTreeSet<_> = mapping.same.iter().map(|(from, _)| *from).collect();
    let lost = event
        .iter()
        .filter(|(place, leaf)| !mapped.contains(place.as_str()) && !is_entry(leaf));
    let lost: BTreeSet<_> = lost.map(|(place, _)| place.as_str()).collect();
    let expected = mapping.only_in_event.iter().map(|(place, _)| *place);
    assert_eq!(lost, expected.collect(), "only in the event");

    let mapped: BTreeSet<_> = mapping.same.iter().map(|(_, to)| *to).collect();
    let is_of_event = |place: &str| {
        let mut entries = entries.iter();
        entries.any(|(entry, name, value)| {
            let is_inside = [format!("{entry}/name"), format!("{entry}/value")];
            is_inside.contains(&place.to_owned())
                && event
                    .values()
                    .any(|leaf| leaf.text == *value && leaf.has_name(name))
        })
    };
    let invented = signals.iter().filter(|(place, _)| {
        !mapped.contains(place.as_str())
            && !is_of_event(place)
            && !place.ends_with("/format_version")
    });
    let invented: BTreeSet<_> = invented
        .map(|(place, leaf)| (place.as_str(), leaf.text.as_str()))
        .collect();
    let expected = mapping.only_in_signals.iter();
    let expected = expected.map(|(place, value, _)| (*place, *value));
    assert_eq!(invented, expected.collect(), "only in the Signals");
}

fn summary(key: &str, title: &str, state: Option<&str>) -> [Option<String>; 3] {
    [Some(key), Some(title), state].map(|text| text.map(str::to_owned))
}

#[test]
fn an_issue_of_github_is_one_signal() {
    assert_same_data(&GITHUB, &mapping::GITHUB);
    let expected = summary("444500041", "CSV export returns 500", Some("active"));
    assert_eq!(GITHUB.summaries(), [expected]);
    assert_eq!(GITHUB.signals()[0]["reference"], "42");
}

#[test]
fn an_event_of_sentry_is_one_signal() {
    assert_same_data(&SENTRY, &mapping::SENTRY);
    let expected = summary("1117540176", "ExportError: export failed", None);
    assert_eq!(SENTRY.summaries(), [expected]);
}

#[test]
fn the_errors_and_frames_of_sentry_turn_around() {
    let list = |json: &Value, place: &str, field: &str| -> Vec<String> {
        let list = json.pointer(place).unwrap().as_array().unwrap().iter();
        list.map(|entry| entry[field].as_str().unwrap().to_owned())
            .collect()
    };
    let (event, signals) = (SENTRY.event(), SENTRY.signals());
    let errors = "/data/event/exception/values";
    assert_eq!(list(&event, errors, "type"), ["KeyError", "ExportError"]);
    assert_eq!(
        list(&signals, "/0/errors", "type"),
        ["ExportError", "KeyError"]
    );
    for (of_event, of_signal) in [(1, 0), (0, 1)] {
        let place = format!("{errors}/{of_event}/stacktrace/frames");
        let mut calls = list(&event, &place, "function");
        calls.reverse();
        let place = format!("/0/errors/{of_signal}/frames");
        assert_eq!(list(&signals, &place, "function"), calls);
    }
    // The line of the call is where the number says.
    let frame = &signals[0]["errors"][1]["frames"][0];
    let first = frame["code"]["first_line"].as_u64().unwrap();
    let position = usize::try_from(frame["line"].as_u64().unwrap() - first).unwrap();
    assert_eq!(frame["code"]["lines"][position], "  return o['price']");
}

#[test]
fn each_issue_in_an_alert_of_glitchtip_is_a_signal() {
    assert_same_data(&GLITCHTIP, &mapping::GLITCHTIP);
    let expected = [
        summary("1234", "KeyError: 'price'", None),
        summary("1240", "Timeout in worker", None),
    ];
    assert_eq!(GLITCHTIP.summaries(), expected);
}

#[test]
fn each_alert_of_alertmanager_is_a_signal() {
    assert_same_data(&ALERTMANAGER, &mapping::ALERTMANAGER);
    let active = summary(
        "c6eadffa33fcdf37",
        "Error rate of shop above 5%",
        Some("active"),
    );
    let ended = summary(
        "1f0d1f0d7c2b7c2b",
        "Error rate of billing above 5%",
        Some("ended"),
    );
    assert_eq!(ALERTMANAGER.summaries(), [active, ended]);
    let signals = ALERTMANAGER.signals();
    assert!(signals[0].get("ended_at").is_none());
    assert_eq!(signals[1]["ended_at"], "2026-08-19T21:05:47.12Z");
}

#[test]
fn an_alert_of_grafana_has_the_id_of_its_rule() {
    assert_same_data(&GRAFANA, &mapping::GRAFANA);
    let expected = summary("41427831fa75cd25", "Disk almost full", Some("active"));
    assert_eq!(GRAFANA.summaries(), [expected]);
    let signals = GRAFANA.signals();
    assert_eq!(signals[0]["rule"]["id"], "cfj2nzmpo21hcf");
    assert!(signals[0].get("ended_at").is_none());
}

#[test]
fn an_event_of_datadog_is_one_signal() {
    assert_same_data(&DATADOG, &mapping::DATADOG);
    let title = "[Triggered on {host:web-1}] High load";
    let expected = summary("1234 host:web-1", title, Some("active"));
    assert_eq!(DATADOG.summaries(), [expected]);
}
