//! Who may do what in a Project: each cell of the table of roles, and the operations of its people. No test here needs a database.

use axum::extract::Extension;
use uuid::Uuid;

use super::contract::{PERSON, PROJECT, openapi, operations, path_of};
use super::model::good_body;
use super::role_check::{as_admin, call, good_cursor, json_request, without_a_role};
use super::*;
use crate::access::{self, Session};
use crate::projects;

pub const LIST: &str = "/api/v1/projects/{project_id}/people";
const CHANGE: &str = "/api/v1/projects/{project_id}/people/{person_id}";
const OTHER_PROJECT: &str = "019b7000-0000-7000-8000-000000000002";

/// A person with `role` in the Project of the tests, and with `other` in another one.
fn with_roles(
    v1: Router<Access>,
    is_admin: bool,
    role: Option<&str>,
    other: &str,
) -> Router<Access> {
    let id = |text: &str| Uuid::parse_str(text).unwrap();
    let mut roles = vec![(id(OTHER_PROJECT), other)];
    roles.extend(role.map(|role| (id(PROJECT), role)));
    v1.route_layer(Extension(Session::with_roles(is_admin, &roles)))
}

// Each has the other role in the other Project, so that a check without the Project fails.
fn as_maintainer(v1: Router<Access>, _: &Access) -> Router<Access> {
    with_roles(v1, false, Some("maintainer"), "viewer")
}

fn as_viewer(v1: Router<Access>, _: &Access) -> Router<Access> {
    with_roles(v1, false, Some("viewer"), "maintainer")
}

fn as_admin_and_viewer(v1: Router<Access>, _: &Access) -> Router<Access> {
    with_roles(v1, true, Some("viewer"), "maintainer")
}

fn with_a_role_elsewhere(v1: Router<Access>, _: &Access) -> Router<Access> {
    with_roles(v1, false, None, "maintainer")
}

fn request(method: &str, path: &str, body: &str) -> Request {
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let body = Body::from(body.to_owned());
    json_request(method, path, Some("application/json"), body)
}

fn change(body: &str) -> Request {
    request("PATCH", &path_of(CHANGE), body)
}

/// Both operations with an input that Fixes can read.
pub fn readable() -> [Request; 2] {
    let list = path_of(LIST);
    [request("GET", &list, ""), change(r#"{"role": "viewer"}"#)]
}

/// The whole answer for a Project that does not exist.
async fn unknown() -> (StatusCode, String) {
    let unknown = read(projects::Error::NotFound.into_response()).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    // `access` answers for the people of a Project, with an error of its own.
    let of_access = access::Error::ProjectNotFound.into_response();
    assert_eq!(read(of_access).await, unknown);
    unknown
}

/// What a role gives for an operation: it goes on to the database, or one of the two refusals.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    Yes,
    Forbidden,
    Hidden,
}

/// The table of roles of Story 2.3. The clock jumps to the next limit, because the database is away.
#[tokio::test(start_paused = true)]
async fn each_role_in_a_project_permits_exactly_its_operations() {
    use Cell::{Forbidden, Hidden, Yes};
    let people: [(&str, Sessions); 6] = [
        ("Admin", as_admin),
        ("Admin who is a Viewer here", as_admin_and_viewer),
        ("Maintainer", as_maintainer),
        ("Viewer", as_viewer),
        ("a role in another Project", with_a_role_elsewhere),
        ("no role", without_a_role),
    ];
    let hidden = unknown().await;
    let mut wrong = Vec::new();
    for (method, template, cells) in [
        ("GET", "/api/v1/projects", [Yes; 6]),
        (
            "POST",
            "/api/v1/projects",
            [Yes, Yes, Forbidden, Forbidden, Forbidden, Forbidden],
        ),
        (
            "GET",
            "/api/v1/projects/{project_id}",
            [Yes, Yes, Yes, Yes, Hidden, Hidden],
        ),
        (
            "PUT",
            "/api/v1/projects/{project_id}/limits",
            [Yes, Yes, Yes, Hidden, Hidden, Hidden],
        ),
        (
            "POST",
            "/api/v1/projects/{project_id}/tests",
            [Yes, Yes, Yes, Hidden, Hidden, Hidden],
        ),
        ("GET", LIST, [Yes, Yes, Yes, Yes, Hidden, Hidden]),
        ("PATCH", CHANGE, [Yes, Yes, Hidden, Hidden, Hidden, Hidden]),
    ] {
        let path = path_of(template);
        for ((person, sessions), expected) in people.into_iter().zip(cells) {
            let answer = call(sessions, 1, request(method, &path, good_body(&path))).await;
            let (status, body) = read(answer).await;
            let given = match status.as_u16() {
                200 | 503 => Yes,
                403 => Forbidden,
                _ if (status, &body) == (hidden.0, &hidden.1) => Hidden,
                _ => panic!("{person}: {method} {path}: {status} {body}"),
            };
            if given != expected {
                wrong.push(format!(
                    "{person}: {method} {template}: {given:?}, not {expected:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Without access, a real ID, an ID of nobody and an ID that is no UUID are the same, also with an input that is not readable.
#[tokio::test(start_paused = true)]
async fn a_project_without_access_gives_the_bytes_of_an_unknown_one() {
    let hidden = unknown().await;
    let page = format!("{LIST}?cursor=x");
    let project = "/api/v1/projects/{project_id}";
    for (method, template, below) in [
        ("GET", project, with_a_role_elsewhere as Sessions),
        ("PUT", &format!("{project}/limits"), as_viewer),
        ("POST", &format!("{project}/tests"), as_viewer),
        ("GET", LIST, with_a_role_elsewhere),
        ("GET", &page, with_a_role_elsewhere),
        ("PATCH", CHANGE, as_maintainer),
    ] {
        for id in [PROJECT, PERSON, "not-a-uuid", "%20"] {
            let path = path_of(&template.replace("{project_id}", id));
            for sessions in [below, without_a_role] {
                for body in [good_body(&path), "{"] {
                    let answer = call(sessions, 1, request(method, &path, body)).await;
                    assert_eq!(read(answer).await, hidden, "{method} {path} {body}");
                }
                if method == "GET" {
                    let head = read(call(sessions, 1, request("HEAD", &path, "")).await).await;
                    assert_eq!(head, (hidden.0, String::new()), "HEAD {path}");
                }
            }
        }
    }
}

/// A role in a Project gives nothing in the install.
#[tokio::test]
async fn each_other_operation_stays_only_for_an_admin() {
    let operations = operations();
    let of_an_admin = operations.iter().filter(|one| one.lowest_role == "admin");
    let of_the_install: Vec<_> = of_an_admin
        .filter(|one| !one.path.contains("{project_id}"))
        .collect();
    assert_eq!(of_the_install.len(), 14, "{of_the_install:?}");
    for operation in of_the_install {
        let path = path_of(&operation.path);
        for sessions in [as_maintainer as Sessions, as_viewer] {
            let request = request(&operation.method, &path, good_body(&path));
            let refused = refusal(call(sessions, 1, request).await).await;
            let name = format!("{} {path}", operation.method);
            assert_eq!(refused, (403, "forbidden".to_owned()), "{name}");
        }
    }
}

#[test]
fn the_contract_declares_the_role_of_each_operation_of_a_project() {
    let operations = operations();
    let of_projects = operations
        .iter()
        .filter(|one| one.path.starts_with("/api/v1/projects"));
    let mut declared: Vec<_> = of_projects
        .map(|one| (&*one.method, &*one.path, &*one.lowest_role))
        .collect();
    declared.sort_unstable();
    let expected = [
        ("GET", "/api/v1/projects", "none"),
        ("GET", "/api/v1/projects/{project_id}", "viewer"),
        ("GET", LIST, "viewer"),
        ("PATCH", CHANGE, "admin"),
        ("POST", "/api/v1/projects", "admin"),
        ("POST", "/api/v1/projects/{project_id}/tests", "maintainer"),
        ("PUT", "/api/v1/projects/{project_id}/limits", "maintainer"),
    ];
    assert_eq!(declared, expected);

    let find = |method: &str, path: &str| {
        let is_same = |one: &&openapi::Operation| (&*one.method, &*one.path) == (method, path);
        operations.iter().find(is_same).unwrap()
    };
    let mut audit = find("PATCH", CHANGE).audit.clone();
    audit.sort_unstable();
    let actions = [
        "approver_named",
        "approver_removed",
        "maintainer_role_given",
        "project_role_taken",
        "viewer_role_given",
    ];
    assert_eq!(audit, actions);
    for (method, path, status, code) in [
        ("GET", LIST, 400, "invalid_request"),
        ("GET", LIST, 404, "not_found"),
        ("GET", LIST, 503, "not_ready"),
        ("PATCH", CHANGE, 400, "invalid_request"),
        ("PATCH", CHANGE, 403, "wrong_origin"),
        ("PATCH", CHANGE, 404, "not_found"),
        ("PATCH", CHANGE, 409, "role_needed"),
        ("PATCH", CHANGE, 409, "approver_by_role"),
        ("PATCH", CHANGE, 503, "not_ready"),
    ] {
        let is_named = find(method, path).declares(status, code);
        assert!(is_named, "{method} {path}: {status} {code}");
    }
    let is_refused = find("GET", "/api/v1/projects").declares(403, "forbidden");
    assert!(!is_refused, "the list needs no role, so it refuses nobody");
}

#[test]
fn the_contract_describes_the_roles_of_a_person_and_the_people_of_a_project() {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let schema_of = |path: &str| {
        let answer = &contract["paths"][path]["get"]["responses"]["200"];
        answer["content"]["application/json"]["schema"]["$ref"].clone()
    };
    let schemas = "#/components/schemas";
    assert_eq!(schema_of(ME), format!("{schemas}/Me"));
    assert_eq!(schema_of(LIST), format!("{schemas}/ProjectPeoplePage"));
    for (name, expected) in [
        ("Person", &["email", "id", "is_admin", "name"][..]),
        ("Me", &["email", "id", "is_admin", "name", "project_roles"]),
        (
            "ProjectPerson",
            &["email", "id", "is_approver", "name", "role"],
        ),
        (
            "ProjectPeoplePage",
            &[
                "approver_count",
                "are_approvers_named",
                "next_cursor",
                "people",
            ],
        ),
    ] {
        let properties = contract["components"]["schemas"][name]["properties"].as_object();
        let mut fields: Vec<_> = properties.into_iter().flat_map(|all| all.keys()).collect();
        fields.sort_unstable();
        assert_eq!(fields, expected, "{name}");
    }
}

/// Each body that the contract describes for a change.
fn bodies_of_the_contract() -> Vec<String> {
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let body = &contract["paths"][CHANGE]["patch"]["requestBody"];
    let body = &body["content"]["application/json"]["schema"]["$ref"];
    assert_eq!(body, "#/components/schemas/ProjectPersonChange");
    let schemas = &contract["components"]["schemas"]["ProjectPersonChange"]["oneOf"];
    let mut bodies = Vec::new();
    for schema in schemas.as_array().unwrap() {
        assert_eq!(schema["additionalProperties"], false, "{schema}");
        let fields = schema["properties"].as_object().unwrap();
        let names: Vec<_> = fields.keys().collect();
        assert_eq!(schema["required"], json!(names), "{schema}");
        assert_eq!(names.len(), 1, "{schema}");
        for (name, field) in fields {
            let both = [json!(true), json!(false)];
            let values = match field["type"].as_str() {
                Some("boolean") => &both[..],
                _ => field["enum"].as_array().unwrap(),
            };
            bodies.extend(
                values
                    .iter()
                    .map(|value| json!({ name: value }).to_string()),
            );
        }
    }
    bodies
}

/// Each wrong body is refused before the database, and the good ones go on to it.
#[tokio::test(start_paused = true)]
async fn a_change_has_exactly_one_of_its_two_fields() {
    let described = bodies_of_the_contract();
    let expected = [
        r#"{"role":"maintainer"}"#,
        r#"{"role":"viewer"}"#,
        r#"{"role":null}"#,
        r#"{"is_approver":true}"#,
        r#"{"is_approver":false}"#,
    ];
    assert_eq!(described, expected);
    for body in &described {
        let (status, answer) = read(call(as_admin, 1, change(body)).await).await;
        assert_eq!(status, 503, "{body}: {answer}");
    }
    let good = r#"{"role": "viewer"}"#;
    let mut wrong = vec![
        // 3 MB is more than Fixes reads, although the text is good JSON.
        change(&(" ".repeat(3 * 1024 * 1024) + good)),
    ];
    for content_type in [None, Some("text/plain")] {
        let path = path_of(CHANGE);
        wrong.push(json_request(
            Method::PATCH,
            &path,
            content_type,
            good.into(),
        ));
    }
    let bodies = [
        "",
        "{",
        "{}",
        "null",
        "true",
        r#""viewer""#,
        r#"["viewer"]"#,
        r#"[{"role": "viewer"}]"#,
        r#"{"role": "admin"}"#,
        r#"{"role": "approver"}"#,
        r#"{"role": "Maintainer"}"#,
        r#"{"role": ""}"#,
        r#"{"role": true}"#,
        r#"{"role": ["viewer"]}"#,
        r#"{"role": {"viewer": null}}"#,
        r#"{"is_approver": null}"#,
        r#"{"is_approver": "true"}"#,
        r#"{"is_approver": 1}"#,
        r#"{"role": "viewer", "is_approver": true}"#,
        r#"{"role": null, "is_approver": false}"#,
        r#"{"role": "viewer", "role": "maintainer"}"#,
        r#"{"role": "viewer", "name": "Mallory"}"#,
        r#"{"is_admin": true}"#,
        r#"{"role": "viewer"} {}"#,
    ];
    wrong.extend(bodies.map(change));
    for (number, request) in wrong.into_iter().enumerate() {
        let refused = refusal(call(as_admin, 1, request).await).await;
        assert_eq!(refused, (400, "invalid_request".to_owned()), "{number}");
    }
}

/// The queries of the two lists of people. A Viewer learns that the query is wrong, because the Project is not hidden there.
#[tokio::test(start_paused = true)]
async fn fixes_refuses_a_query_that_it_cannot_read() {
    let list = |template: &str, query: &str| {
        let path = format!("{}?{query}", path_of(template));
        api_request(Method::GET, &path, &[], None)
    };
    let cursor = format!("cursor={}", good_cursor(LIST));
    let answer = call(as_viewer, 1, list(LIST, &cursor)).await;
    assert_not_ready(read(answer).await);
    for query in ["cursor=", "cursor=x", &format!("{cursor}&{cursor}")] {
        let refused = refusal(call(as_viewer, 1, list(LIST, query)).await).await;
        assert_eq!(refused, (400, "invalid_request".to_owned()), "{query}");
    }

    let people = "/api/v1/people";
    let contract: Value = serde_yaml::from_str(openapi::FILE).unwrap();
    let parameters = contract["paths"][people]["get"]["parameters"].as_array();
    let mut parameters = parameters.unwrap().iter();
    let search = parameters.find(|one| one["name"] == "search").unwrap();
    assert_eq!(search["schema"]["minLength"], 1);
    assert_eq!(search["schema"]["maxLength"], 100);
    // A sign is not a byte: each of these has two bytes.
    let (longest, too_long) = ("%C3%A4".repeat(100), "%C3%A4".repeat(101));
    for query in [
        "search=a",
        "search=%25",
        &format!("search={longest}"),
        &format!("without_role_in={PROJECT}"),
        &format!("search=ada&without_role_in={PROJECT}&{cursor}"),
    ] {
        let answer = call(as_admin, 1, list(people, query)).await;
        assert_not_ready(read(answer).await);
    }
    for query in [
        "search=",
        "search=a&search=b",
        // PostgreSQL has no text with this sign, and that is no failure of the database.
        "search=%00",
        &format!("search={too_long}"),
        "without_role_in=",
        "without_role_in=not-a-uuid",
        &format!("without_role_in={PROJECT}&without_role_in={PROJECT}"),
    ] {
        let refused = refusal(call(as_admin, 1, list(people, query)).await).await;
        assert_eq!(refused, (400, "invalid_request".to_owned()), "{query}");
        let refused = refusal(call(as_maintainer, 1, list(people, query)).await).await;
        assert_eq!(refused, (403, "forbidden".to_owned()), "{query}");
    }
}
