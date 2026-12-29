//! What the server refuses, with the exact reason.

use serde_json::json;

use super::{Refusal, SignalFormat, TIMES, assert_refused, at, smallest, with};

#[test]
fn a_text_that_is_no_json_is_refused_with_its_position() {
    let format = SignalFormat::new().unwrap();
    let nested = [vec![b'['; 200], vec![b']'; 200]].concat();
    let cases: [(&[u8], usize, usize); 5] = [
        (b"", 1, 0),
        (b"{\n\"key\": }", 2, 8),
        (b"{\"key\": \"\xff\"}", 1, 10),
        (br#"{"key": "\ud800"}"#, 1, 16),
        (&nested, 1, 128),
    ];
    for (text, line, column) in cases {
        let expected = Refusal::NotJson { line, column };
        assert_eq!(format.read(text).err(), Some(expected));
    }
    assert!(format.read(smallest().to_string().as_bytes()).is_ok());
}

#[test]
fn each_required_field_is_named() {
    for field in ["format_version", "key", "title"] {
        let mut signal = smallest();
        signal.as_object_mut().unwrap().remove(field);
        assert_refused(&signal, &format!("/{field}"), "required");
    }
    let labels = json!([{"name": "a"}, {"value": "b"}]);
    assert_refused(&with("labels", labels), "/labels/1/name", "required");
    let frame = json!({"code": {"first_line": 1}});
    assert_refused(
        &with("errors", json!([{"frames": [frame]}])),
        "/errors/0/frames/0/code/lines",
        "required",
    );
}

#[test]
fn an_unknown_field_is_refused_at_each_level() {
    let rule = "additionalProperties";
    for field in ["source", "kind", "Title"] {
        assert_refused(&with(field, json!("sentry")), "", rule);
    }
    let frame = |frame| with("errors", json!([{"frames": [frame]}]));
    for (signal, place) in [
        (with("rule", json!({"id": "7", "kind": "a"})), "/rule"),
        (with("labels", json!([{"name": "a", "x": 1}])), "/labels/0"),
        (with("errors", json!([{"type": "a", "x": 1}])), "/errors/0"),
        (frame(json!({"line": 1, "x": 1})), "/errors/0/frames/0"),
        (
            frame(json!({"code": {"lines": [], "x": 1}})),
            "/errors/0/frames/0/code",
        ),
        (with("history", json!([{"x": 1}])), "/history/0"),
    ] {
        assert_refused(&signal, place, rule);
    }
}

#[test]
fn another_version_is_refused_by_its_number() {
    for version in [json!("1.1"), json!("2.0"), json!("1"), json!(1.0)] {
        // A later version can have these fields, before and after its number. The reason is still the version.
        let signal = json!({
            "a_later_field": "a",
            "format_version": version,
            "key": "42",
            "title": "CSV export returns 500",
            "z_later_field": "z",
        });
        assert_refused(&signal, "/format_version", "const");
    }
}

#[test]
fn a_wrong_type_is_refused() {
    assert_refused(&json!([smallest()]), "", "type");
    assert_refused(&with("title", json!(null)), "/title", "type");
    assert_refused(&with("key", json!(42)), "/key", "type");
    assert_refused(&with("labels", json!({"a": "b"})), "/labels", "type");
    assert_refused(
        &with("is_shortened", json!("true")),
        "/is_shortened",
        "type",
    );
    let errors = json!([{"frames": [{"line": 1.5}]}]);
    assert_refused(&with("errors", errors), "/errors/0/frames/0/line", "type");
    assert_refused(&with("state", json!("firing")), "/state", "enum");
}

#[test]
fn an_empty_text_is_refused_where_it_says_nothing() {
    for field in ["key", "title", "text", "release"] {
        assert_refused(&with(field, json!("")), &format!("/{field}"), "minLength");
    }
    let labels = json!([{"name": ""}]);
    assert_refused(&with("labels", labels), "/labels/0/name", "minLength");
}

#[test]
fn a_rule_without_id_and_name_and_an_empty_error_are_refused() {
    let rule = json!({"query": "up == 0"});
    assert_refused(&with("rule", rule), "/rule", "anyOf");
    assert_refused(&with("errors", json!([{}])), "/errors/0", "minProperties");
}

#[test]
fn the_sign_nul_is_refused() {
    let nul = "a\0b\n";
    for field in ["key", "title", "text"] {
        assert_refused(&with(field, json!(nul)), &format!("/{field}"), "pattern");
    }
    for (label, place) in [
        (json!({"name": nul}), "/details/0/name"),
        (json!({"name": "a", "value": nul}), "/details/0/value"),
    ] {
        assert_refused(&with("details", json!([label])), place, "pattern");
    }
    let errors = json!([{"frames": [{"code": {"lines": [nul]}}]}]);
    let place = "/errors/0/frames/0/code/lines/0";
    assert_refused(&with("errors", errors), place, "pattern");
}

#[test]
fn an_address_that_is_not_safe_to_open_is_refused() {
    for (address, rule) in [
        ("javascript:alert(1)", "pattern"),
        ("ftp://example.com/a", "pattern"),
        ("https://octocat@example.com/", "pattern"),
        ("https://octocat:word@example.com/", "pattern"),
        ("https://:word@example.com/", "pattern"),
        ("https://", "pattern"),
        ("https:///path", "pattern"),
        ("https://:8080/", "pattern"),
        ("https://?a=b", "pattern"),
        ("https:example.com", "pattern"),
        ("/acme/shop/issues/42", "pattern"),
        ("https://example.com/a b", "format"),
        ("https://example.com\\@example.org/", "pattern"),
        ("https://example.com/\0", "format"),
        ("", "pattern"),
    ] {
        for field in ["url", "rule/url"] {
            assert_refused(&at(field, json!(address)), &format!("/{field}"), rule);
        }
    }
}

#[test]
fn a_time_without_an_offset_or_outside_the_calendar_is_refused() {
    for time in [
        "2026-08-19T21:06:17",
        "2026-02-30T00:00:00Z",
        "2026-08-19",
        "2026-08-19 21:06:17Z",
        "1787173577",
        "",
    ] {
        for place in TIMES {
            assert_refused(&at(place, json!(time)), &format!("/{place}"), "format");
        }
    }
}
