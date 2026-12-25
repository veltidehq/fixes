//! Each operation of the contract refuses a person below its role with the answer that the contract declares.

use uuid::Uuid;

use super::{GRACE, add_person, contract, end, people_rows, refusal, signed_in};
use crate::{ADA, SESSIONS, TestResult, install};

const GOOD: Option<(&str, &str)> = Some(("application/json", r#"{"is_admin": true}"#));
const BROKEN: Option<(&str, &str)> = Some(("application/json", "{"));

#[tokio::test]
async fn container_each_operation_refuses_a_person_below_its_role() -> TestResult {
    let operations = contract::read(contract::FILE)?;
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
    let own = install.fixes.url.clone();
    let before = people_rows(&install).await?;

    let mut calls = Vec::new();
    for (operation, (status, code)) in &with_a_role {
        let method = operation.method.as_str();
        let path = operation.path.replace("{person_id}", &third);
        assert!(!path.contains('{'), "this test has no value for {path}");
        let earlier = calls.len();
        if method == "GET" {
            calls.push((operation, path.clone(), None));
            let head = grace.send("HEAD", &path, None).await?;
            assert_eq!((head.status, &*head.body), (*status, ""), "HEAD {path}");
        } else {
            // A person below the role learns nothing about the input or the people.
            let of_nobody = operation.path.replace("{person_id}", &nobody);
            calls.push((operation, of_nobody, GOOD));
            calls.extend([BROKEN, GOOD].map(|content| (operation, path.clone(), content)));
        }
        for (_, path, content) in &calls[earlier..] {
            let answer = grace.send_body(method, path, Some(&own), *content).await?;
            let expected = (*status, (*code).to_owned());
            assert_eq!(refusal(&answer), expected, "{method} {path} {content:?}");
        }
    }
    assert_eq!(people_rows(&install).await?, before);
    assert_eq!(install.fixes.number(SESSIONS).await?, 2);

    // The same calls of an Admin pass the role check, so the role was the cause of each refusal.
    for (operation, path, content) in &calls {
        let method = &operation.method;
        let answer = ada.send_body(method, path, Some(&own), *content).await?;
        let is_refused_for_the_role = [401, 403].contains(&answer.status);
        assert!(!is_refused_for_the_role, "{method} {path} {answer:?}");
        if answer.status != 200 {
            let (status, code) = refusal(&answer);
            assert!(operation.declares(status, &code), "{method} {path} {code}");
        }
    }
    let good_calls = calls.iter().filter(|call| !call.1.contains(&nobody));
    for (operation, path, _) in good_calls.filter(|call| call.2 != BROKEN) {
        let method = &operation.method;
        let answer = ada.send_body(method, path, Some(&own), GOOD).await?;
        assert_eq!(answer.status, 200, "{method} {path} {answer:?}");
    }
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
