//! What the contract says about the five operations of GitHub. No test here needs a database.

use std::collections::BTreeSet;

use super::contract::openapi::Operation;
use super::contract::{operations, path_of};
use super::model::{CODE, good_body};
use super::role_check::{as_admin, call, json_request};
use super::*;

const READ: (&str, &str) = ("GET", "/api/v1/github-settings");
const START: (&str, &str) = ("POST", "/api/v1/github-registrations");
const FORM: (&str, &str) = ("GET", "/api/v1/github-registrations/{registration_id}/form");
const CONNECT: (&str, &str) = ("POST", "/api/v1/github-apps");
const TEST: (&str, &str) = ("POST", "/api/v1/github-tests");

fn request((method, path): (&str, &str), body: String) -> Request {
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let content_type = Some("application/json");
    json_request(method, &path_of(path), content_type, body.into())
}

/// Each operation with an input that Fixes can read.
pub fn readable() -> [Request; 5] {
    [READ, START, FORM, CONNECT, TEST].map(|id| request(id, good_body(id.1).to_owned()))
}

/// A start and returns that Fixes cannot read. Each return has the code, which an error of the JSON library can repeat.
pub fn unreadable() -> Vec<Request> {
    let good = good_body(CONNECT.1);
    let bodies = [
        json!(CODE).to_string(),
        json!([CODE, "a-state"]).to_string(),
        good[..good.len() - 1].to_owned(),
        json!({"code": CODE}).to_string(),
        json!({"code": CODE, "state": 1}).to_string(),
        json!({"code": CODE, "state": "a-state", CODE: "x"}).to_string(),
    ];
    let returns = bodies.map(|body| request(CONNECT, body));
    let start = request(START, json!({"address": 1}).to_string());
    returns.into_iter().chain([start]).collect()
}

/// The database is away here, so Fixes knows without a question that it never made such a value.
#[tokio::test]
async fn a_state_and_an_id_with_another_form_are_unknown() {
    let body = json!({"code": CODE, "state": "\u{0}"}).to_string();
    let answer = call(as_admin, 1, request(CONNECT, body)).await;
    let unknown = (400, "registration_unknown".to_owned());
    assert_eq!(refusal(answer).await, unknown);
    let form = "/api/v1/github-registrations/not-a-uuid/form";
    let answer = call(as_admin, 1, request(("GET", form), String::new())).await;
    assert_eq!(refusal(answer).await, (404, "not_found".to_owned()));
}

fn operation(id: (&str, &str)) -> Operation {
    let is_same = |one: &Operation| (&*one.method, &*one.path) == id;
    let found = operations().into_iter().find(is_same);
    found.unwrap_or_else(|| panic!("the contract does not have {id:?}"))
}

#[test]
fn only_an_admin_calls_the_operations_of_github() {
    let of_github: BTreeSet<_> = operations()
        .into_iter()
        .filter(|one| one.path.contains("github"))
        .map(|one| (one.method, one.path, one.below))
        .collect();
    let expected = [READ, START, FORM, CONNECT, TEST]
        .map(|(method, path)| (method.to_owned(), path.to_owned(), Some((403, "forbidden"))));
    assert_eq!(of_github, BTreeSet::from(expected));
}

#[test]
fn the_contract_names_the_refusals_of_the_github_operations() {
    for (id, status, code) in [
        (READ, 503, "not_ready"),
        (START, 400, "invalid_request"),
        (START, 400, "address_not_permitted"),
        (START, 503, "not_ready"),
        (FORM, 404, "not_found"),
        (FORM, 503, "not_ready"),
        (CONNECT, 400, "invalid_request"),
        (CONNECT, 400, "registration_unknown"),
        (CONNECT, 403, "forbidden"),
        (CONNECT, 503, "not_ready"),
        (TEST, 400, "not_connected"),
        (TEST, 503, "not_ready"),
    ] {
        let is_named = operation(id).declares(status, code);
        assert!(is_named, "{id:?} does not name {status} {code}");
    }
}

/// A start and a test change no setting. Their operations need the reason here to declare `none`.
#[test]
fn only_the_return_from_github_writes_entries() {
    let entries = [
        "github_app_connected",
        "github_private_key_saved",
        "github_webhook_secret_saved",
    ];
    let mut of_the_return = operation(CONNECT).audit;
    of_the_return.sort_unstable();
    assert_eq!(of_the_return, entries);
    for id in [START, TEST] {
        assert!(operation(id).audit.is_empty(), "{id:?}");
    }
}
