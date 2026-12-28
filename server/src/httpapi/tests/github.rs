//! What the contract says about the five operations of GitHub. No test here needs a database.

use std::collections::BTreeSet;

use super::contract::openapi::Operation;
use super::contract::operations;

const READ: (&str, &str) = ("GET", "/api/v1/github-settings");
const START: (&str, &str) = ("POST", "/api/v1/github-registrations");
const FORM: (&str, &str) = ("GET", "/api/v1/github-registrations/{registration_id}/form");
const CONNECT: (&str, &str) = ("POST", "/api/v1/github-apps");
const TEST: (&str, &str) = ("POST", "/api/v1/github-tests");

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
