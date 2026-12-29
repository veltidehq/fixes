//! Signals at the edge of the format that the server accepts.

use serde_json::json;

use super::{assert_accepted, smallest, with};

#[test]
fn the_smallest_signal_is_accepted() {
    assert_accepted(&smallest());
}

#[test]
fn an_empty_value_or_line_of_code_stays() {
    let empty = json!([{"name": "note", "value": ""}, {"name": "monitor"}]);
    assert_accepted(&with("labels", empty.clone()));
    let frame = json!({"variables": empty, "code": {"lines": ["", "  return 1", ""]}});
    assert_accepted(&with("errors", json!([{"frames": [frame]}])));
}

#[test]
fn a_rule_needs_only_an_id_or_a_name() {
    for rule in [json!({"id": "7"}), json!({"name": "Disk full"})] {
        assert_accepted(&with("rule", rule));
    }
}

#[test]
fn a_group_of_errors_names_the_error_that_each_one_caused() {
    let errors = json!([
        {"type": "ExceptionGroup"},
        {"type": "KeyError", "cause_of": 0},
        {"type": "ValueError", "cause_of": 0},
    ]);
    assert_accepted(&with("errors", errors));
}

#[test]
fn addresses_of_the_tools_are_accepted() {
    for address in [
        "http://a1b2c3:9090",
        "http://prometheus_1:9090/graph?g0.expr=up+%3E+0.05",
        "https://[2001:db8::1]:3000/d/abc#panel",
        "https://example.com?at=a@example.com",
        "https://example.com/@octocat",
    ] {
        assert_accepted(&with("url", json!(address)));
    }
}

#[test]
fn times_with_an_offset_are_accepted() {
    for time in [
        "2026-08-19T21:06:17Z",
        "2026-08-19T21:06:17.677000Z",
        "2026-04-15T15:50:20+02:00",
        "2028-02-29T00:00:00-03:30",
    ] {
        assert_accepted(&with("occurred_at", json!(time)));
    }
}
