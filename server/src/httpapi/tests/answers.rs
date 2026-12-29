//! The JSON of the server has the fields and the types of `api/openapi.yaml`.

use std::collections::{BTreeMap, BTreeSet};

use super::contract::openapi;
use super::*;
// NOTE: by its name, because a module of these tests has the same one.
use crate::github;
use crate::projects;

const SCHEMAS: &str = "#/components/schemas/";

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_f64() => "number",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The types that a schema permits. A `$ref` in `oneOf` is an object here.
fn types(schema: &Value) -> BTreeSet<&str> {
    if let Some(options) = schema["oneOf"].as_array() {
        let is_null = |option: &Value| option["type"] == "null";
        let types = options.iter().map(is_null);
        return types
            .map(|is_null| if is_null { "null" } else { "object" })
            .collect();
    }
    match &schema["type"] {
        Value::Array(types) => types.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    }
}

/// Says where `value` is not what `schema` says. Adds the type of each field to `seen`.
fn compare(
    contract: &Value,
    schema: &Value,
    value: &Value,
    place: &str,
    seen: &mut BTreeMap<String, BTreeSet<&'static str>>,
) -> Result<(), String> {
    if let Some(address) = schema["$ref"].as_str() {
        let name = address.strip_prefix(SCHEMAS).unwrap_or_default();
        let schema = &contract["components"]["schemas"][name];
        return compare(contract, schema, value, name, seen);
    }
    let own_type = type_of(value);
    if let Some(options) = schema["oneOf"].as_array() {
        seen.entry(place.to_owned()).or_default().insert(own_type);
        let is_for_value = |option: &&Value| (option["type"] == "null") == value.is_null();
        let option = options.iter().find(is_for_value);
        let option = option.ok_or(format!("{place} is {own_type}"))?;
        return compare(contract, option, value, place, seen);
    }
    if let Some(known) = schema["enum"].as_array()
        && !known.contains(value)
    {
        return Err(format!("{place} does not know {value}"));
    }
    if !types(schema).contains(own_type) {
        return Err(format!("{place} is {own_type}"));
    }
    seen.entry(place.to_owned()).or_default().insert(own_type);
    if let Some(items) = value.as_array() {
        for item in items {
            compare(
                contract,
                &schema["items"],
                item,
                &format!("{place}[]"),
                seen,
            )?;
        }
    }
    let Some(fields) = value.as_object() else {
        return Ok(());
    };
    if schema["properties"].is_null() {
        return Ok(());
    }
    let own: BTreeSet<_> = fields.keys().map(String::as_str).collect();
    let declared = schema["properties"].as_object().ok_or("no properties")?;
    let declared: BTreeSet<_> = declared.keys().map(String::as_str).collect();
    let required = schema["required"].as_array().ok_or("no required fields")?;
    let required: BTreeSet<_> = required.iter().filter_map(Value::as_str).collect();
    if own != declared || own != required {
        return Err(format!(
            "{place} has {own:?}, not {declared:?}, {required:?}"
        ));
    }
    for (name, field) in fields {
        let schema = &schema["properties"][name];
        compare(contract, schema, field, &format!("{place}.{name}"), seen)?;
    }
    Ok(())
}

fn schema_of(name: &str) -> Value {
    json!({"$ref": format!("{SCHEMAS}{name}")})
}

fn contract() -> Value {
    serde_yaml::from_str(openapi::FILE).unwrap()
}

#[test]
fn each_answer_has_the_fields_and_types_of_its_schema() {
    let contract = contract();
    let mut examples = access::answer_examples();
    examples.extend(agent::answer_examples());
    examples.extend(github::answer_examples());
    examples.extend(projects::answer_examples());
    let mut seen = BTreeMap::new();
    for (name, example) in &examples {
        compare(&contract, &schema_of(name), example, name, &mut seen).unwrap();
    }
    // A type that the contract permits and no answer has is a promise that nobody keeps.
    for (place, seen) in &seen {
        let Some((name, field)) = place.split_once('.') else {
            continue;
        };
        let fields = &contract["components"]["schemas"][name]["properties"];
        let schema = match field.strip_suffix("[]") {
            Some(list) => &fields[list]["items"],
            None => &fields[field],
        };
        assert_eq!(*seen, types(schema), "{place}");
    }

    // The page has words for each reason of the contract, and the server gives no other one.
    for schema in [
        "ModelTest",
        "GithubAppResult",
        "GithubTest",
        "ProjectConnection",
        "ProjectResult",
    ] {
        let reasons: Vec<_> = examples
            .iter()
            .filter(|(name, _)| *name == schema)
            .map(|(_, example)| &example["reason"])
            .collect();
        let declared = &contract["components"]["schemas"][schema]["properties"]["reason"]["enum"];
        assert_eq!(json!(reasons), *declared, "{schema}");
    }

    let (mut answers, mut files) = (0, 0);
    for (path, item) in contract["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            let answers_of = &operation["responses"];
            let Some(answer) = answers_of.get("200").or(answers_of.get("201")) else {
                continue;
            };
            let content = answer["content"].as_object().unwrap();
            assert_eq!(content.len(), 1, "{method} {path} has one kind of answer");
            // A file or a page is one text without fields. `access::audit::file` and `github::form` have their own tests.
            if let Some(file) = content.get("text/csv").or(content.get("text/html")) {
                assert_eq!(file["schema"], json!({"type": "string"}), "{path}");
                files += 1;
                continue;
            }
            let schema = &content["application/json"]["schema"]["$ref"];
            let is_an_example = |(name, _): &(&str, Value)| schema_of(name)["$ref"] == *schema;
            let has_example = examples.iter().any(is_an_example);
            assert!(has_example, "{method} {path} has no example of {schema}");
            answers += 1;
        }
    }
    assert_eq!((answers, files), (18, 2));
}

#[test]
fn an_answer_with_another_field_or_type_fails_the_same_check() {
    let contract = contract();
    let person = json!({"id": "1", "name": "Ada", "email": null, "is_admin": true});
    let problem = |name: &str, value: &Value| {
        compare(
            &contract,
            &schema_of(name),
            value,
            name,
            &mut BTreeMap::new(),
        )
        .err()
    };
    assert_eq!(problem("Person", &person), None);
    for (field, value) in [
        ("subject", json!("x")),
        ("is_admin", json!("true")),
        ("name", Value::Null),
    ] {
        let mut wrong = person.clone();
        wrong[field] = value;
        assert!(problem("Person", &wrong).is_some(), "{wrong}");
        let page = json!({"people": [wrong], "next_cursor": null});
        assert!(problem("PeoplePage", &page).is_some(), "{page}");
    }
    let entry = |subject: Value| {
        let party = json!({"id": "1", "name": "Ada", "email": null});
        json!({
            "id": "1", "created_at": "2020-03-10T12:00:00.000000Z", "action": "model_changed",
            "person": party, "run": null, "subject": subject, "project": null,
        })
    };
    assert_eq!(problem("AuditEntry", &entry(Value::Null)), None);
    let unknown_kind = json!({"kind": "planet", "id": "1", "name": "x", "email": null});
    for subject in [json!("x"), json!({"id": "1"}), unknown_kind] {
        assert!(problem("AuditEntry", &entry(subject)).is_some());
    }
    let unknown = json!({"reason": "bad_weather", "status": null});
    assert!(problem("ModelTest", &unknown).is_some());
    let mut missing = person.clone();
    missing.as_object_mut().unwrap().remove("email");
    assert!(problem("Person", &missing).is_some());
}

#[tokio::test]
async fn each_refusal_has_the_fields_of_the_error_schema() {
    let contract = contract();
    let of_httpapi = [
        Error::NotReady,
        Error::WrongOrigin,
        Error::Forbidden,
        Error::NotFound,
        Error::MethodNotAllowed,
    ];
    let of_access = [
        access::Error::NotSetUp,
        access::Error::SignedOut,
        access::Error::Forbidden,
        access::Error::InvalidRequest,
        access::Error::TooManyEntries,
        access::Error::NotFound,
        access::Error::ProjectNotFound,
        access::Error::LastAdmin,
        access::Error::RoleNeeded,
        access::Error::ApproverByRole,
        access::Error::Database("a cause for the log".to_owned()),
    ];
    let of_agent = [
        agent::Error::InvalidRequest,
        agent::Error::AddressNotPermitted,
        agent::Error::KeyNeeded,
        agent::Error::Encryption,
        agent::Error::Client,
        agent::Error::Database("a cause for the log".to_owned()),
    ];
    let of_github = [
        github::Error::InvalidRequest,
        github::Error::Forbidden,
        github::Error::AddressNotPermitted,
        github::Error::NotFound,
        github::Error::RegistrationUnknown,
        github::Error::NotConnected,
        github::Error::Database("a cause for the log".to_owned()),
    ];
    let of_projects = [
        projects::Error::InvalidRequest,
        projects::Error::Forbidden,
        projects::Error::NotFound,
        projects::Error::RepositoryTaken,
        projects::Error::Github(github::Error::NotConnected),
        projects::Error::Database("a cause for the log".to_owned()),
    ];
    let of_httpapi = of_httpapi.map(Error::into_response).into_iter();
    let of_access = of_access.map(access::Error::into_response).into_iter();
    let of_agent = of_agent.map(agent::Error::into_response).into_iter();
    let of_github = of_github.map(github::Error::into_response).into_iter();
    let of_projects = of_projects.map(projects::Error::into_response).into_iter();
    let answers = of_httpapi
        .chain(of_access)
        .chain(of_agent)
        .chain(of_github)
        .chain(of_projects);
    for answer in answers {
        let (_, body) = read(answer).await;
        let body = serde_json::from_str(&body).unwrap();
        let schema = schema_of("Error");
        compare(&contract, &schema, &body, "Error", &mut BTreeMap::new()).unwrap();
    }
}
