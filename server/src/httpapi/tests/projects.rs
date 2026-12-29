//! What the contract says about the five operations of the Projects. No test here needs a database.

use super::contract::{PROJECT, openapi, operations, path_of};
use super::model::good_body;
use super::role_check::{as_admin, call, json_request, without_a_role};
use super::*;
use crate::github;
use crate::projects;

const LIST: (&str, &str) = ("GET", "/api/v1/projects");
const ADD: (&str, &str) = ("POST", "/api/v1/projects");
const READ: (&str, &str) = ("GET", "/api/v1/projects/{project_id}");
const LIMITS: (&str, &str) = ("PUT", "/api/v1/projects/{project_id}/limits");
const TEST: (&str, &str) = ("POST", "/api/v1/projects/{project_id}/tests");

fn request((method, path): (&str, &str), body: String) -> Request {
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    json_request(method, path, Some("application/json"), body.into())
}

/// Each operation with an input that Fixes can read.
pub fn readable() -> [Request; 5] {
    [LIST, ADD, READ, LIMITS, TEST].map(|(method, template)| {
        let path = path_of(template);
        let body = good_body(&path).to_owned();
        request((method, &path), body)
    })
}

/// Adds that Fixes cannot read. A person below the role gets 403 for them.
pub fn unreadable_of_the_install() -> Vec<Request> {
    let add = |body: Value| request(ADD, body.to_string());
    vec![
        request(ADD, String::new()),
        add(json!(["Billing", "acme/billing"])),
        add(json!({"name": "Billing"})),
        add(json!({"name": "", "repository": "acme/billing"})),
        add(json!({"name": "Billing", "repository": "billing"})),
        add(json!({"name": "Billing", "repository": "acme/billing", "more": "x"})),
    ]
}

/// The list needs no role, so nobody gets 403 there.
#[tokio::test]
async fn a_page_of_projects_that_fixes_cannot_read_is_refused_to_each_person() {
    for sessions in [as_admin as Sessions, without_a_role] {
        for query in ["cursor=", "cursor=x"] {
            let page = format!("{}?{query}", LIST.1);
            let answer = call(sessions, 1, request(("GET", &page), String::new())).await;
            let expected = (400, "invalid_request".to_owned());
            assert_eq!(refusal(answer).await, expected, "{query}");
        }
    }
}

/// Nobody without access learns that a Project exists: each answer is the one for an address that does not exist.
#[tokio::test]
async fn a_person_below_the_role_gets_the_answer_for_an_unknown_project() {
    let unknown = projects::Error::NotFound.into_response();
    let unknown = read(unknown).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    for (method, template) in [READ, LIMITS, TEST] {
        for project in [PROJECT, "not-a-uuid"] {
            let path = template.replace("{project_id}", project);
            for body in [good_body(&path), "{"] {
                let request = request((method, &path), body.to_owned());
                let answer = read(call(without_a_role, 1, request).await).await;
                assert_eq!(answer, unknown, "{method} {path}");
            }
        }
        // The database is away here, so Fixes knows without a question that no Project has this ID.
        let path = template.replace("{project_id}", "not-a-uuid");
        let request = request((method, &path), good_body(&path).to_owned());
        let answer = read(call(as_admin, 1, request).await).await;
        assert_eq!(answer, unknown, "{method} {path}");
    }
}

#[tokio::test]
async fn limits_that_fixes_cannot_read_are_refused() {
    let path = path_of(LIMITS.1);
    for body in [
        "",
        "[3, 1800]",
        r#"{"runs_at_one_time": 3}"#,
        r#"{"runs_at_one_time": "3", "run_time_seconds": 1800}"#,
        r#"{"runs_at_one_time": 3, "run_time_seconds": 1800.5}"#,
        r#"{"runs_at_one_time": 101, "run_time_seconds": 1800}"#,
        r#"{"runs_at_one_time": 3, "run_time_seconds": 90}"#,
    ] {
        let answer = call(as_admin, 1, request((LIMITS.0, &path), body.to_owned())).await;
        let expected = (400, "invalid_request".to_owned());
        assert_eq!(refusal(answer).await, expected, "{body}");
    }
}

/// The largest and the smallest values of the contract go on to the database, which is away.
#[tokio::test(start_paused = true)]
async fn fixes_reads_the_values_that_the_contract_describes() {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let schemas = &contract["components"]["schemas"];
    let limits = &schemas["ProjectLimits"]["properties"];
    let path = path_of(LIMITS.1);
    for end in ["minimum", "maximum"] {
        let body = json!({
            "runs_at_one_time": limits["runs_at_one_time"][end],
            "run_time_seconds": limits["run_time_seconds"][end],
        });
        assert!(body["run_time_seconds"].is_u64(), "{body}");
        let answer = call(as_admin, 1, request((LIMITS.0, &path), body.to_string())).await;
        assert_not_ready(read(answer).await);
    }
    assert_eq!(limits["run_time_seconds"]["multipleOf"], 60);
    let new = &schemas["NewProject"]["properties"];
    assert_eq!(new["name"]["maxLength"], 100);
    // Two parts of 100 signs and the `/`.
    assert_eq!(new["repository"]["maxLength"], 201);
    let part = "a".repeat(100);
    let body = json!({"name": part, "repository": format!("{part}/{part}")});
    let answer = call(as_admin, 1, request(ADD, body.to_string())).await;
    assert_not_ready(read(answer).await);
}

#[tokio::test]
async fn the_contract_names_the_refusals_of_the_project_operations() {
    use projects::Error::*;
    let operations = operations();
    let not_connected = || Github(github::Error::NotConnected);
    for (id, error, expected) in [
        (LIST, InvalidRequest, (400, "invalid_request")),
        (ADD, InvalidRequest, (400, "invalid_request")),
        (ADD, not_connected(), (400, "not_connected")),
        (ADD, Forbidden, (403, "forbidden")),
        (ADD, RepositoryTaken, (409, "repository_taken")),
        (ADD, Github(github::Error::Client), (503, "not_ready")),
        (READ, NotFound, (404, "not_found")),
        (LIMITS, InvalidRequest, (400, "invalid_request")),
        (LIMITS, NotFound, (404, "not_found")),
        (TEST, not_connected(), (400, "not_connected")),
        (TEST, NotFound, (404, "not_found")),
        (TEST, Database("a cause".to_owned()), (503, "not_ready")),
    ] {
        let (status, code) = refusal(error.into_response()).await;
        assert_eq!((status, &*code), expected, "{id:?}");
        let is_same = |one: &&openapi::Operation| (&*one.method, &*one.path) == id;
        let operation = operations.iter().find(is_same).unwrap();
        assert!(operation.declares(status, &code), "{id:?}: {code}");
    }
}
