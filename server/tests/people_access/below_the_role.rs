//! Each operation of the contract refuses a person below its role with the answer that the contract declares.

use uuid::Uuid;

use super::{GRACE, add_person, contract, end, people_rows, refusal, signed_in};
use crate::model_settings::{KEY, MODEL, SETTINGS, TESTS, change};
use crate::{ADA, SESSIONS, TestResult, install};

const BROKEN: Option<(&str, &str)> = Some(("application/json", "{"));

#[tokio::test]
async fn container_each_operation_refuses_a_person_below_its_role() -> TestResult {
    let operations = contract::read(contract::FILE)?;
    // The list of the Projects refuses nobody. `projects/hidden.rs` proves that it shows only the own ones.
    let list = operations
        .iter()
        .find(|one| (&*one.method, &*one.path) == ("GET", "/api/v1/projects"));
    assert_eq!(list.map(|one| &*one.lowest_role), Some("none"));
    let with_a_role = operations
        .iter()
        .filter_map(|operation| Some((operation, operation.below?)));
    let with_a_role: Vec<_> = with_a_role.collect();
    for expected in [
        ("GET", "/api/v1/people"),
        ("PATCH", "/api/v1/people/{person_id}"),
        ("GET", "/api/v1/sign-in-settings"),
        ("GET", "/api/v1/audit-entries"),
        ("GET", "/api/v1/audit-entries/export"),
        ("GET", "/api/v1/model-settings"),
        ("PUT", "/api/v1/model-settings"),
        ("POST", "/api/v1/model-tests"),
        ("GET", "/api/v1/github-settings"),
        ("POST", "/api/v1/github-registrations"),
        ("GET", "/api/v1/github-registrations/{registration_id}/form"),
        ("POST", "/api/v1/github-apps"),
        ("POST", "/api/v1/github-tests"),
        ("POST", "/api/v1/projects"),
        ("GET", "/api/v1/projects/{project_id}"),
        ("PUT", "/api/v1/projects/{project_id}/limits"),
        ("POST", "/api/v1/projects/{project_id}/tests"),
        ("GET", "/api/v1/projects/{project_id}/people"),
        ("PATCH", "/api/v1/projects/{project_id}/people/{person_id}"),
    ] {
        let is_closed = |(operation, _): &(&contract::Operation, _)| {
            (&*operation.method, &*operation.path) == expected
        };
        assert!(
            with_a_role.iter().any(is_closed),
            "{expected:?} needs no role"
        );
    }

    let install = install("below_the_role", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (mut grace, _) = signed_in(&install, GRACE).await?;
    let third = add_person(&install, install.provider.issuer(), 1, false).await?;
    let nobody = Uuid::now_v7().to_string();
    // There is no App, with which an Admin could add one.
    let project: String = sqlx::query_scalar(
        "INSERT INTO projects.projects (id, name, github_address, repository_id, repository)
         VALUES (gen_random_uuid(), 'Billing', 'https://github.com', 7, 'acme/billing') RETURNING id::text",
    )
    .fetch_one(&install.fixes.database)
    .await?;
    let own = install.fixes.url.clone();
    let before = people_rows(&install).await?;
    // Nothing listens at the address, so a test of the model ends at once.
    let model = change("http://127.0.0.1:1/v1", MODEL, Some(KEY));

    // Each call, and what it gives to an Admin.
    let mut calls = Vec::new();
    for (operation, (status, code)) in &with_a_role {
        let method = operation.method.as_str();
        // Ada has no registration, no App and no code, so each operation that needs one refuses also her.
        let refused = match (method, &*operation.path) {
            ("GET", "/api/v1/github-registrations/{registration_id}/form") => {
                Some((404, "not_found"))
            }
            ("POST", "/api/v1/github-apps") => Some((400, "registration_unknown")),
            (
                "POST",
                "/api/v1/github-tests" | "/api/v1/projects" | "/api/v1/projects/{project_id}/tests",
            ) => Some((400, "not_connected")),
            _ => None,
        };
        let path = operation.path.replace("{person_id}", &third);
        let path = path.replace("{registration_id}", &nobody);
        let path = path.replace("{project_id}", &project);
        assert!(!path.contains('{'), "this test has no value for {path}");
        let earlier = calls.len();
        if method == "GET" {
            calls.push((operation, path.clone(), None, refused));
            let head = grace.send("HEAD", &path, None).await?;
            assert_eq!((head.status, &*head.body), (*status, ""), "HEAD {path}");
        } else {
            // A person below the role learns nothing about the input or the people.
            let of_nobody = operation.path.replace("{person_id}", &nobody);
            let of_nobody = of_nobody.replace("{project_id}", &nobody);
            let body = match operation.path.as_str() {
                SETTINGS | TESTS => model.as_str(),
                "/api/v1/github-registrations" => r#"{"address": "https://github.com"}"#,
                "/api/v1/github-apps" => r#"{"code": "a-code", "state": "a-state"}"#,
                "/api/v1/projects" => r#"{"name": "Ledger", "repository": "acme/ledger"}"#,
                "/api/v1/projects/{project_id}/limits" => {
                    r#"{"runs_at_one_time": 3, "run_time_seconds": 1800}"#
                }
                "/api/v1/projects/{project_id}/people/{person_id}" => r#"{"role": "viewer"}"#,
                _ => r#"{"is_admin": true}"#,
            };
            let good = Some(("application/json", body));
            if of_nobody != path {
                calls.push((operation, of_nobody, good, Some((404, "not_found"))));
            }
            // The tests of GitHub and of a Project read no body.
            let reads_no_body = [
                "/api/v1/github-tests",
                "/api/v1/projects/{project_id}/tests",
            ];
            if !reads_no_body.contains(&&*operation.path) {
                let refused = Some((400, "invalid_request"));
                calls.push((operation, path.clone(), BROKEN, refused));
            }
            calls.push((operation, path.clone(), good, refused));
        }
        for (_, path, content, _) in &calls[earlier..] {
            let answer = grace.send_body(method, path, Some(&own), *content).await?;
            let expected = (*status, (*code).to_owned());
            assert_eq!(refusal(&answer), expected, "{method} {path} {content:?}");
        }
    }
    assert_eq!(people_rows(&install).await?, before);
    assert_eq!(install.fixes.number(SESSIONS).await?, 2);

    // The same calls of an Admin pass the role check, so the role was the cause of each refusal.
    for (operation, path, content, refused) in &calls {
        let method = &operation.method;
        let answer = ada.send_body(method, path, Some(&own), *content).await?;
        if let Some((status, code)) = refused {
            let expected = (*status, (*code).to_owned());
            assert_eq!(refusal(&answer), expected, "{method} {path} {content:?}");
            assert!(operation.declares(*status, code), "{method} {path} {code}");
        } else {
            let is_done = [200, 201, 204].contains(&answer.status);
            assert!(is_done, "{method} {path} {answer:?}");
        }
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
