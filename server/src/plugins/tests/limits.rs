//! Each limit of the format: the largest value passes, and one more is refused.

use serde_json::{Value, json};

use super::{SignalFormat, TIMES, assert_accepted, assert_refused, at, smallest};
use crate::plugins::Refusal;

const SHORT: usize = 1_000;
const LONG: usize = 65_536;
const MAX_BYTES: usize = 1_048_576;

#[track_caller]
fn assert_limit(place: &str, rule: &str, largest: Value, too_large: Value) {
    assert_accepted(&at(place, largest));
    assert_refused(&at(place, too_large), &format!("/{place}"), rule);
}

#[test]
fn each_text_has_its_limit() {
    let short = [
        "key",
        "reference",
        "event_id",
        "title",
        "severity",
        "release",
        "environment",
        "rule/id",
        "rule/name",
        "labels/0/name",
        "details/0/name",
        "errors/0/details/0/name",
        "errors/0/frames/0/variables/0/name",
        "errors/0/frames/0/details/0/name",
        "history/0/category",
        "history/0/severity",
        "history/0/details/0/name",
    ];
    let long = [
        "text",
        "rule/query",
        "labels/0/value",
        "details/0/value",
        "errors/0/type",
        "errors/0/message",
        "errors/0/module",
        "errors/0/details/0/value",
        "errors/0/frames/0/file",
        "errors/0/frames/0/path",
        "errors/0/frames/0/module",
        "errors/0/frames/0/function",
        "errors/0/frames/0/code/lines/0",
        "errors/0/frames/0/variables/0/value",
        "errors/0/frames/0/details/0/value",
        "history/0/message",
        "history/0/details/0/value",
    ];
    let places = short.map(|place| (place, SHORT)).into_iter();
    for (place, limit) in places.chain(long.map(|place| (place, LONG))) {
        // Signs of one byte and of four bytes, because the limit counts signs.
        for sign in ["a", "🦀"] {
            let text = |signs: usize| json!(sign.repeat(signs));
            assert_limit(place, "maxLength", text(limit), text(limit + 1));
        }
        // Only here, an empty text is information.
        if place.ends_with("/value") || place.ends_with("/code/lines/0") {
            assert_accepted(&at(place, json!("")));
        } else {
            assert_refused(&at(place, json!("")), &format!("/{place}"), "minLength");
        }
    }
}

#[test]
fn each_address_has_its_limit() {
    let address = |signs: usize| json!(format!("https://e.com/{}", "a".repeat(signs - 14)));
    for place in ["url", "rule/url"] {
        assert_limit(place, "maxLength", address(8_192), address(8_193));
    }
}

#[test]
fn a_time_has_at_most_nine_digits_after_the_second() {
    let time = |digits: usize| json!(format!("2026-08-19T21:06:17.{}+02:00", "1".repeat(digits)));
    for place in TIMES {
        assert_limit(place, "pattern", time(9), time(10));
        assert_refused(&at(place, time(15)), &format!("/{place}"), "maxLength");
    }
}

#[test]
fn each_list_has_its_limit() {
    let named = json!({"name": "a"});
    for (place, entry, limit) in [
        ("labels", &named, 1_000),
        ("details", &named, 1_000),
        ("errors/0/details", &named, 1_000),
        ("errors/0/frames/0/variables", &named, 1_000),
        ("errors/0/frames/0/details", &named, 1_000),
        ("history/0/details", &named, 1_000),
        ("errors", &json!({"type": "KeyError"}), 100),
        ("errors/0/frames", &json!({"line": 1}), 500),
        ("errors/0/frames/0/code/lines", &json!("a"), 100),
        ("history", &json!({"message": "a"}), 500),
    ] {
        let list = |entries: usize| json!(vec![entry; entries]);
        assert_limit(place, "maxItems", list(limit), list(limit + 1));
    }
}

#[test]
fn each_number_has_its_limits() {
    for (place, largest) in [
        ("errors/0/frames/0/line", 2_147_483_647_u32),
        ("errors/0/frames/0/column", 2_147_483_647),
        ("errors/0/frames/0/code/first_line", 2_147_483_647),
        ("errors/0/cause_of", 99),
    ] {
        assert_limit(place, "maximum", json!(largest), json!(largest + 1));
        assert_limit(place, "minimum", json!(0), json!(-1));
    }
}

/// A Signal of exactly this size, with spaces after the JSON.
fn text_of(size: usize) -> Vec<u8> {
    let mut text = serde_json::to_vec(&smallest()).unwrap();
    text.resize(size, b' ');
    text
}

#[test]
fn a_signal_has_at_most_one_mebibyte() {
    let format = SignalFormat::new().unwrap();
    assert!(format.read(&text_of(MAX_BYTES)).is_ok());

    let expected = Refusal::TooLarge {
        size: MAX_BYTES + 1,
        limit: MAX_BYTES,
    };
    assert_eq!(format.read(&text_of(MAX_BYTES + 1)).err(), Some(expected));
}

#[test]
fn the_size_comes_before_the_json() {
    let refusal = SignalFormat::new()
        .unwrap()
        .read(&vec![b'{'; MAX_BYTES + 1])
        .err();
    assert!(matches!(refusal, Some(Refusal::TooLarge { .. })));
}
