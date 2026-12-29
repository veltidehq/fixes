//! The schema itself: valid, closed, with limits and descriptions, and without words that only Fixes uses.

use serde_json::Value;

const SCHEMA: &str = include_str!("../../../../schemas/signal/v1/signal.schema.json");
const README: &str = include_str!("../../../../schemas/signal/README.md");

/// Terms of Fixes and of WebAssembly. A reader of the format knows neither.
const FOREIGN: [&str; 23] = [
    "run",
    "problem",
    "project",
    "diagnosis",
    "reproduction",
    "verified",
    "confirmed",
    "mark",
    "fix pr",
    "pr rule",
    "approver",
    "maintainer",
    "runtime",
    "plugin",
    "source",
    "fixes",
    "webassembly",
    "wasm",
    "wasmtime",
    "wasi",
    "wit",
    "component model",
    "wit bindgen",
];

/// The foreign terms in a text, as whole words, in the singular or the plural.
fn foreign_in(text: &str) -> Vec<&'static str> {
    let words: Vec<String> = text
        .split(|sign: char| !sign.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let text = format!(" {} ", words.join(" "));
    let is_there =
        |term: &&str| text.contains(&format!(" {term} ")) || text.contains(&format!(" {term}s "));
    FOREIGN.into_iter().filter(is_there).collect()
}

#[test]
fn the_schema_and_its_page_have_no_foreign_term() {
    assert_eq!(foreign_in(SCHEMA), Vec::<&str>::new());
    assert_eq!(foreign_in(README), Vec::<&str>::new());
}

#[test]
fn a_planted_term_is_found() {
    for term in FOREIGN {
        for planted in [
            format!("{SCHEMA} The {term}."),
            format!("{README}\n`{}`", term.to_uppercase()),
            format!("{README} {}s", term.replace(' ', "\n")),
        ] {
            assert!(foreign_in(&planted).contains(&term), "{term}");
        }
    }
    assert_eq!(foreign_in(r#"{"source_id": 1}"#), ["source"]);
}

#[test]
fn the_schema_is_valid_for_its_draft() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert!(jsonschema::draft202012::meta::is_valid(&schema));
}

/// Adds each rule that this part of the schema or a part of it breaks.
fn check(place: &str, part: &Value, faults: &mut Vec<String>) {
    let has = |keyword: &str| part.get(keyword).is_some();
    let mut need = |is_met: bool, what: &str| {
        if !is_met {
            faults.push(format!("{place}: {what}"));
        }
    };
    let is_reference = has("$ref");
    match part["type"].as_str() {
        Some("object") => need(part["additionalProperties"] == false, "is not closed"),
        Some("array") => need(has("maxItems") && has("items"), "has no limit"),
        Some("string") => {
            need(has("maxLength"), "has no limit");
            need(has("pattern") || has("format"), "permits NUL");
        }
        Some("integer") => need(has("minimum") && has("maximum"), "has no limits"),
        Some("boolean") => {}
        Some(_) => need(false, "has a type that this test does not know"),
        None => need(
            is_reference || has("const") || has("enum"),
            "permits each value",
        ),
    }
    // The items of a list can take their description from the part that they refer to.
    need(is_reference || has("description"), "has no description");

    for keyword in ["properties", "$defs"] {
        for (name, inner) in part[keyword].as_object().into_iter().flatten() {
            let place = format!("{place}/{keyword}/{name}");
            if inner.get("description").is_none() {
                faults.push(format!("{place}: has no description"));
            }
            check(&place, inner, faults);
        }
    }
    if let Some(items) = part.get("items") {
        check(&format!("{place}/items"), items, faults);
    }
}

fn faults_of(schema: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    check("", schema, &mut faults);
    faults
}

#[test]
fn each_level_is_closed_has_limits_and_a_description() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    assert_eq!(faults_of(&schema), Vec::<String>::new());
}

#[test]
fn a_part_without_a_limit_is_found() {
    for (place, keyword, fault) in [
        ("", "additionalProperties", "is not closed"),
        ("/$defs/frame", "additionalProperties", "is not closed"),
        (
            "/$defs/named_values/items",
            "additionalProperties",
            "is not closed",
        ),
        ("/$defs/value", "maxLength", "has no limit"),
        ("/$defs/value", "pattern", "permits NUL"),
        ("/properties/errors", "maxItems", "has no limit"),
        ("/$defs/line_number", "maximum", "has no limits"),
        ("/properties/state", "enum", "permits each value"),
        ("/properties/key", "description", "has no description"),
    ] {
        let mut schema: Value = serde_json::from_str(SCHEMA).unwrap();
        let part = schema.pointer_mut(place).unwrap().as_object_mut().unwrap();
        assert!(part.remove(keyword).is_some());
        assert_eq!(faults_of(&schema), [format!("{place}: {fault}")]);
    }
}
