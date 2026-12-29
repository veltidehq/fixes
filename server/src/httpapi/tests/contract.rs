//! `api/openapi.yaml` and the router say the same. No test here needs a database.

use super::super::roles::{LowestRole, RULES};
use super::*;
// NOTE: by its name, because a module of these tests has the same one.
use crate::access::actor::ProjectRole;
use crate::github;

#[path = "../../../tests/contract/mod.rs"]
pub mod openapi;

pub const PERSON: &str = "019b4f2a-7c1e-7d3a-9a55-0d1c6f3b8e21";
const REGISTRATION: &str = "019b6000-0000-7000-8000-000000000099";
pub const PROJECT: &str = "019b7000-0000-7000-8000-000000000001";
const COOKIE: Option<&str> = Some("__Host-fixes-session=a-secret");
const ADMIN_ONLY: Option<(u16, &str)> = Some((403, "forbidden"));
const HIDDEN: Option<(u16, &str)> = Some((404, "not_found"));

pub fn operations() -> Vec<openapi::Operation> {
    openapi::read(openapi::FILE).unwrap()
}

/// The address of an operation with a value for each name in it.
pub fn path_of(template: &str) -> String {
    let path = template.replace("{person_id}", PERSON);
    let path = path.replace("{registration_id}", REGISTRATION);
    let path = path.replace("{project_id}", PROJECT);
    assert!(!path.contains('{'), "the tests have no value for {path}");
    path
}

/// A contract with one operation, whose `x-access` is the text of `access`.
fn planted(access: &str) -> String {
    let answers = "responses:\n        \"403\":\n          description: \"`forbidden`: no role.\"";
    format!("paths:\n  /api/v1/people:\n    get:\n{access}      {answers}\n")
}

const DECLARED: &str = "      x-access:\n        lowest_role: admin\n        project_scope: none\n        below: forbidden\n";

#[test]
fn each_operation_declares_its_role_and_scope() {
    let operations = operations();
    let declared: Vec<_> = operations
        .iter()
        .map(|operation| (&*operation.method, &*operation.path, operation.below))
        .collect();
    for expected in [
        ("GET", "/api/v1/people/me", None),
        ("DELETE", "/api/v1/sessions/current", None),
        ("GET", "/api/v1/people", ADMIN_ONLY),
        ("PATCH", "/api/v1/people/{person_id}", ADMIN_ONLY),
        ("GET", "/api/v1/sign-in-settings", ADMIN_ONLY),
        ("GET", "/api/v1/audit-entries", ADMIN_ONLY),
        ("GET", "/api/v1/audit-entries/export", ADMIN_ONLY),
        ("GET", "/api/v1/model-settings", ADMIN_ONLY),
        ("PUT", "/api/v1/model-settings", ADMIN_ONLY),
        ("POST", "/api/v1/model-tests", ADMIN_ONLY),
        ("GET", "/api/v1/github-settings", ADMIN_ONLY),
        ("POST", "/api/v1/github-registrations", ADMIN_ONLY),
        (
            "GET",
            "/api/v1/github-registrations/{registration_id}/form",
            ADMIN_ONLY,
        ),
        ("POST", "/api/v1/github-apps", ADMIN_ONLY),
        ("POST", "/api/v1/github-tests", ADMIN_ONLY),
        // Each person sees the own Projects there, and perhaps none.
        ("GET", "/api/v1/projects", None),
        ("POST", "/api/v1/projects", ADMIN_ONLY),
        ("GET", "/api/v1/projects/{project_id}", HIDDEN),
        ("PUT", "/api/v1/projects/{project_id}/limits", HIDDEN),
        ("POST", "/api/v1/projects/{project_id}/tests", HIDDEN),
        ("GET", "/api/v1/projects/{project_id}/people", HIDDEN),
        (
            "PATCH",
            "/api/v1/projects/{project_id}/people/{person_id}",
            HIDDEN,
        ),
    ] {
        assert!(declared.contains(&expected), "{expected:?} in {declared:?}");
    }
}

/// The model key goes to an address of the Admin, so the contract names each refusal of these operations.
#[test]
fn the_contract_names_the_refusals_of_the_model_operations() {
    let operations = operations();
    let read = ("GET", "/api/v1/model-settings");
    let save = ("PUT", "/api/v1/model-settings");
    let test = ("POST", "/api/v1/model-tests");
    for (id, status, code) in [
        (read, 403, "forbidden"),
        (read, 503, "not_ready"),
        (save, 400, "invalid_request"),
        (save, 400, "address_not_permitted"),
        (save, 400, "key_needed"),
        (save, 403, "forbidden"),
        (save, 503, "not_ready"),
        (test, 400, "invalid_request"),
        (test, 400, "address_not_permitted"),
        (test, 400, "key_needed"),
        (test, 403, "forbidden"),
        (test, 503, "not_ready"),
    ] {
        let is_same = |one: &&openapi::Operation| (&*one.method, &*one.path) == id;
        let operation = operations.iter().find(is_same);
        let is_named = operation.is_some_and(|operation| operation.declares(status, code));
        assert!(is_named, "{id:?} does not name {status} {code}");
    }
}

#[tokio::test]
async fn the_server_enforces_what_the_contract_declares() {
    let mut enforced = Vec::new();
    for rule in &RULES {
        let (role, below) = match rule.lowest_role {
            LowestRole::None => ("none", None),
            LowestRole::InProject(ProjectRole::Viewer) => ("viewer", Some(Error::NotFound)),
            LowestRole::InProject(ProjectRole::Maintainer) => ("maintainer", Some(Error::NotFound)),
            LowestRole::Admin { below } => ("admin", Some(below)),
        };
        let below = match below {
            Some(below) => Some(refusal(below.into_response()).await),
            None => None,
        };
        let (method, path) = (rule.method.to_string(), rule.path.to_owned());
        enforced.push((method, path, role.to_owned(), below));
    }
    let mut declared: Vec<_> = operations()
        .into_iter()
        .map(|operation| {
            let below = operation.below;
            // The refusal is also an answer of the operation, so a reader of the contract sees it.
            let is_named = below.is_none_or(|(status, code)| operation.declares(status, code));
            assert!(is_named, "{} {}", operation.method, operation.path);
            let below = below.map(|(status, code)| (status, code.to_owned()));
            (
                operation.method,
                operation.path,
                operation.lowest_role,
                below,
            )
        })
        .collect();
    enforced.sort_unstable();
    declared.sort_unstable();
    assert_eq!(enforced, declared, "RULES, then api/openapi.yaml");
}

#[test]
fn a_contract_with_a_wrong_declaration_fails_the_same_check() {
    let good = openapi::read(&planted(DECLARED)).unwrap();
    let [operation] = &good[..] else {
        panic!("not one operation: {good:?}");
    };
    assert_eq!(
        (&*operation.method, &*operation.path),
        ("GET", "/api/v1/people")
    );
    assert_eq!(operation.below, ADMIN_ONLY);
    assert!(operation.declares(403, "forbidden"));
    assert!(!operation.declares(403, "wrong_origin"));
    assert!(!operation.declares(404, "forbidden"));
    let hidden = DECLARED.replace("below: forbidden", "below: not_found");
    let hidden = openapi::read(&planted(&hidden)).unwrap();
    assert_eq!(hidden[0].below, Some((404, "not_found")));

    let without = |line: &str| DECLARED.replace(&format!("        {line}\n"), "");
    let with = |from: &str, to: &str| DECLARED.replace(from, to);
    let wrong = [
        (String::new(), "no x-access"),
        (without("lowest_role: admin"), "no lowest_role"),
        (without("project_scope: none"), "no project_scope"),
        (without("below: forbidden"), "no below"),
        (
            with("role: admin", "role: maintainer"),
            "lowest_role maintainer",
        ),
        (
            with("scope: none", "scope: project"),
            "project_scope project",
        ),
        (with("below: forbidden", "below: gone"), "below gone"),
        (
            with("below: forbidden", "below: 403"),
            "below is not a word",
        ),
        (with("role: admin", "role: none"), "no role to be below"),
        (with("below:", "belw:"), "unknown field belw"),
    ];
    for (access, expected) in wrong {
        assert_ne!(access, DECLARED, "{expected}");
        let problem = openapi::read(&planted(&access)).unwrap_err();
        let names_both = problem.starts_with("GET /api/v1/people: ") && problem.contains(expected);
        assert!(names_both, "{expected}: {problem}");
    }
    // The scope follows the address: with a Project in it, and only then, the operation is of that Project.
    let of_a_project = |access: &str| {
        let contract = planted(access).replace("/api/v1/people", "/api/v1/x/{project_id}/y");
        openapi::read(&contract)
    };
    let scoped = with("scope: none", "scope: project");
    assert_eq!(of_a_project(&scoped).unwrap()[0].below, ADMIN_ONLY);
    // A role in a Project hides the Project, so it has only this one answer.
    for role in ["viewer", "maintainer"] {
        let shown = scoped.replace("role: admin", &format!("role: {role}"));
        let problem = of_a_project(&shown).unwrap_err();
        assert!(
            problem.contains(&format!("lowest_role {role}")),
            "{problem}"
        );
        let hidden = shown.replace("below: forbidden", "below: not_found");
        let hidden = of_a_project(&hidden).unwrap();
        assert_eq!((&*hidden[0].lowest_role, hidden[0].below), (role, HIDDEN));
    }
    let problem = of_a_project(DECLARED).unwrap_err();
    assert!(problem.contains("project_scope none"), "{problem}");
    // The check reads each operation, not only the first one.
    let later = "  /api/v1/later:\n    post:\n      responses: {}\n";
    let problem = openapi::read(&(planted(DECLARED) + later)).unwrap_err();
    assert_eq!(problem, "POST /api/v1/later: no x-access");
    assert_eq!(
        openapi::read("paths: {}").unwrap_err(),
        "the contract has no operations"
    );
}

/// The real router refuses with `expected`, and the contract names that answer for the operation.
async fn assert_refused(
    operation: &openapi::Operation,
    is_set_up: bool,
    request: Request,
    expected: (u16, &str),
) {
    let name = format!("{} {}", request.method(), request.uri());
    let (status, code) = refusal(send("contract", 1, is_set_up, request).await).await;
    assert_eq!((status, &*code), expected, "{name}");
    let is_named = operation.declares(status, &code);
    assert!(
        is_named,
        "the contract does not name {expected:?} for {name}"
    );
}

/// A contract with one operation that changes something, whose `x-audit` is the text of `audit`.
fn planted_change(method: &str, audit: &str) -> String {
    let answers = "responses:\n        \"403\":\n          description: \"`forbidden`: no role.\"";
    let actions =
        "components:\n  schemas:\n    AuditAction:\n      enum: [role_given, role_taken]\n";
    format!(
        "paths:\n  /api/v1/people/{{person_id}}:\n    {method}:\n{DECLARED}{audit}      {answers}\n{actions}"
    )
}

/// A later operation that changes something cannot leave the audit record out.
#[test]
fn each_operation_that_changes_something_declares_its_audit_actions() {
    let audit_of = |audit: &str| openapi::read(&planted_change("patch", audit));
    let both = audit_of("      x-audit: [role_given, role_taken]\n").unwrap();
    assert_eq!(both[0].audit, ["role_given", "role_taken"]);
    let none = audit_of("      x-audit: none\n").unwrap();
    assert!(none[0].audit.is_empty());
    for (audit, expected) in [
        ("", "no x-audit"),
        ("      x-audit: []\n", "x-audit is empty"),
        ("      x-audit: role_given\n", "not a list of actions"),
        ("      x-audit: nothing\n", "not a list of actions"),
        ("      x-audit: [1]\n", "not a word"),
        ("      x-audit: [role_given, role_lost]\n", "role_lost"),
        ("      x-audit: [role_given, role_given]\n", "two times"),
    ] {
        for method in ["patch", "put", "post", "delete"] {
            let problem = openapi::read(&planted_change(method, audit)).unwrap_err();
            let operation = format!("{} /api/v1/people/{{person_id}}: ", method.to_uppercase());
            let names_both = problem.starts_with(&operation) && problem.contains(expected);
            assert!(names_both, "{expected}: {problem}");
        }
    }
    // A read writes no entry, so a GET that declares one is a mistake.
    assert!(openapi::read(&planted_change("get", "")).is_ok());
    let problem = openapi::read(&planted_change("get", "      x-audit: none\n")).unwrap_err();
    assert!(problem.contains("a GET changes nothing"), "{problem}");

    let mut actions = openapi::audit_actions(openapi::FILE).unwrap();
    actions.sort_unstable();
    let expected = [
        "approver_named",
        "approver_removed",
        "first_admin_named",
        "github_app_connected",
        "github_private_key_saved",
        "github_webhook_secret_saved",
        "maintainer_role_given",
        "model_changed",
        "model_key_saved",
        "project_added",
        "project_limits_changed",
        "project_role_taken",
        "role_given",
        "role_taken",
        "viewer_role_given",
    ];
    assert_eq!(actions, expected);
    let mut of_the_server = access::audit::Action::ALL.map(access::audit::Action::name);
    of_the_server.sort_unstable();
    assert_eq!(of_the_server[..], actions, "`Action`, then `AuditAction`");
    let operations = operations();
    let audit = |method: &str, path: &str| {
        let is_same = |one: &&openapi::Operation| (&*one.method, &*one.path) == (method, path);
        operations.iter().find(is_same).unwrap().audit.clone()
    };
    let change = audit("PATCH", "/api/v1/people/{person_id}");
    assert_eq!(change, ["role_given", "role_taken"]);
    let mut save = audit("PUT", "/api/v1/model-settings");
    save.sort_unstable();
    assert_eq!(save, ["model_changed", "model_key_saved"]);
    // Each operation that may declare `none`. A new one needs a reason here.
    let without_entries = operations
        .iter()
        .filter(|operation| operation.method != "GET" && operation.audit.is_empty());
    let mut without_entries: Vec<_> = without_entries
        .map(|operation| (&*operation.method, &*operation.path))
        .collect();
    without_entries.sort_unstable();
    // A sign-out changes only the session of the person who asks. The start of a registration gives Fixes nothing yet.
    // The two tests of a connection save nothing. The test of a Project saves its result, and the name that GitHub changed.
    let expected = [
        ("DELETE", "/api/v1/sessions/current"),
        ("POST", "/api/v1/github-registrations"),
        ("POST", "/api/v1/github-tests"),
        ("POST", "/api/v1/model-tests"),
        ("POST", "/api/v1/projects/{project_id}/tests"),
    ];
    assert_eq!(without_entries, expected);
}

/// The clock of this test jumps to the next limit, because each question to the database waits for one.
#[tokio::test(start_paused = true)]
async fn each_operation_of_the_contract_is_closed_as_the_contract_says() {
    let operations = operations();
    for operation in &operations {
        let path = path_of(&operation.path);
        let method = Method::from_bytes(operation.method.as_bytes()).unwrap();
        for (is_set_up, cookie, expected) in [
            (false, COOKIE, (503, "sign_in_not_set_up")),
            (true, None, (401, "signed_out")),
            (true, COOKIE, (503, "not_ready")),
        ] {
            let request = api_request(method.clone(), &path, &[FIXES], cookie);
            assert_refused(operation, is_set_up, request, expected).await;
        }
        if method != Method::GET {
            let other_site = api_request(method.clone(), &path, &["https://evil.example"], COOKIE);
            assert_refused(operation, true, other_site, (403, "wrong_origin")).await;
        }

        // A method that the contract does not have for this address is no operation.
        let is_declared = |other: &Method| {
            let is_same = |one: &openapi::Operation| {
                one.path == operation.path && one.method == other.as_str()
            };
            operations.iter().any(is_same)
        };
        let methods = [
            Method::GET,
            Method::PUT,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
        ];
        for other in methods.iter().filter(|other| !is_declared(other)) {
            let request = api_request(other.clone(), &path, &[FIXES], COOKIE);
            let refused = refusal(send("contract-method", 1, true, request).await).await;
            let expected = (405, "method_not_allowed".to_owned());
            assert_eq!(refused, expected, "{other} {path}");
        }
    }
}

/// Some of these need a database, so without one no request of a test gets them.
#[tokio::test]
async fn the_contract_names_each_refusal_after_the_role_check() {
    let operations = operations();
    let named = |id: (&str, &str), status: u16, code: &str| {
        let is_same = |one: &&openapi::Operation| (&*one.method, &*one.path) == id;
        let operation = operations.iter().find(is_same).unwrap();
        operation.declares(status, code)
    };
    let list = ("GET", "/api/v1/people");
    let change = ("PATCH", "/api/v1/people/{person_id}");
    let entries = ("GET", "/api/v1/audit-entries");
    let export = ("GET", "/api/v1/audit-entries/export");
    let save = ("PUT", "/api/v1/model-settings");
    let test = ("POST", "/api/v1/model-tests");
    let people = ("GET", "/api/v1/projects/{project_id}/people");
    let person = ("PATCH", "/api/v1/projects/{project_id}/people/{person_id}");
    for operation in [save, test] {
        for error in [
            agent::Error::InvalidRequest,
            agent::Error::AddressNotPermitted,
            agent::Error::KeyNeeded,
            agent::Error::Encryption,
            agent::Error::Client,
            agent::Error::Database("a cause for the log".to_owned()),
        ] {
            let (status, code) = refusal(error.into_response()).await;
            assert!(named(operation, status, &code), "{operation:?}: {code}");
        }
    }
    let start = ("POST", "/api/v1/github-registrations");
    let form = ("GET", "/api/v1/github-registrations/{registration_id}/form");
    let connect = ("POST", "/api/v1/github-apps");
    let test_github = ("POST", "/api/v1/github-tests");
    for (operation, error) in [
        (start, github::Error::InvalidRequest),
        (start, github::Error::AddressNotPermitted),
        (start, github::Error::Random),
        (form, github::Error::NotFound),
        (connect, github::Error::InvalidRequest),
        (connect, github::Error::RegistrationUnknown),
        (connect, github::Error::Forbidden),
        (connect, github::Error::Client),
        (connect, github::Error::Task),
        (test_github, github::Error::NotConnected),
        (test_github, github::Error::Encryption),
        (test_github, github::Error::Database("a cause".to_owned())),
    ] {
        let (status, code) = refusal(error.into_response()).await;
        assert!(named(operation, status, &code), "{operation:?}: {code}");
    }
    for (operation, error, expected) in [
        (
            list,
            access::Error::InvalidRequest,
            (400, "invalid_request"),
        ),
        (
            change,
            access::Error::InvalidRequest,
            (400, "invalid_request"),
        ),
        (
            entries,
            access::Error::InvalidRequest,
            (400, "invalid_request"),
        ),
        (
            export,
            access::Error::InvalidRequest,
            (400, "invalid_request"),
        ),
        (
            export,
            access::Error::TooManyEntries,
            (400, "too_many_entries"),
        ),
        (change, access::Error::Forbidden, (403, "forbidden")),
        (change, access::Error::NotFound, (404, "not_found")),
        (change, access::Error::LastAdmin, (409, "last_admin")),
        (people, access::Error::ProjectNotFound, (404, "not_found")),
        (person, access::Error::ProjectNotFound, (404, "not_found")),
        (person, access::Error::NotFound, (404, "not_found")),
        (person, access::Error::RoleNeeded, (409, "role_needed")),
        (
            person,
            access::Error::ApproverByRole,
            (409, "approver_by_role"),
        ),
    ] {
        let (status, code) = refusal(error.into_response()).await;
        assert_eq!((status, &*code), expected);
        assert!(
            named(operation, status, &code),
            "{operation:?}: {expected:?}"
        );
    }
}
