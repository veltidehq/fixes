//! Changes that Fixes refuses: nobody with this ID, an input that is not readable, another site. Nothing is saved.

use super::{MAINTAINER, NAME, NO_ROLE, NOBODY, REMOVE_NAME, VIEWER};
use super::{add_project, assert_hidden, change, changed, entries, people_path, person, role_rows};
use crate::people_access::{GRACE, end, refusal, signed_in};
use crate::{ADA, TestResult, install};

const EACH_CHANGE: [&str; 5] = [MAINTAINER, VIEWER, NO_ROLE, NAME, REMOVE_NAME];

#[tokio::test]
async fn container_a_change_of_nobody_or_in_no_project_saves_nothing() -> TestResult {
    let install = install("people_nobody", "ada@example.com").await?;
    let (mut ada, ada_id) = signed_in(&install, ADA).await?;
    // NOTE: not the name of the Project, because CodeQL takes that word for private data in a message.
    let project = add_project(&install, "Billing").await?;
    changed(&mut ada, &project, &ada_id, VIEWER).await?;
    let (rows, before) = (role_rows(&install).await?, entries(&install).await?);
    assert_eq!((rows.len(), before.len()), (1, 1));

    for body in EACH_CHANGE {
        // The ID of the Project is the ID of no person.
        for unknown in [NOBODY, &project, "not-a-uuid", "0"] {
            let answer = change(&mut ada, &project, unknown, body).await?;
            let case = format!("{unknown} {body}");
            assert_eq!(refusal(&answer), (404, "not_found".to_owned()), "{case}");
            let message = &answer.json()?["error"]["message"];
            assert_eq!(*message, "This person does not exist.", "{case}");
        }
        for unknown in [NOBODY, &ada_id, "not-a-uuid"] {
            for of in [&*ada_id, NOBODY] {
                let answer = change(&mut ada, unknown, of, body).await?;
                assert_hidden(&answer, &format!("{unknown} {of} {body}"));
            }
        }
    }
    assert_eq!(role_rows(&install).await?, rows);
    assert_eq!(entries(&install).await?, before);
    end(install, &[&ada], &[ADA]).await
}

#[tokio::test]
async fn container_a_change_needs_a_session_the_own_site_and_a_readable_body() -> TestResult {
    let install = install("people_input", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let (grace, grace_id) = signed_in(&install, GRACE).await?;
    let project = add_project(&install, "Billing").await?;
    let nobody = person(&install, 1).await?;
    let own = install.fixes.url.clone();
    let path = format!("{}/{grace_id}", people_path(&project));
    let good = Some(("application/json", MAINTAINER));

    for origin in [None, Some("null"), Some("https://evil.example")] {
        let answer = ada.send_body("PATCH", &path, origin, good).await?;
        let expected = (403, "wrong_origin".to_owned());
        assert_eq!(refusal(&answer), expected, "{origin:?}");
    }
    let mut stranger = install.fixes.browser();
    let answer = change(&mut stranger, &project, &grace_id, MAINTAINER).await?;
    assert_eq!(refusal(&answer), (401, "signed_out".to_owned()));
    let answer = stranger.get(&people_path(&project)).await?;
    assert_eq!(refusal(&answer), (401, "signed_out".to_owned()));
    // The unit tests have each wrong body. These three prove the order with a database: the input, then the person.
    for body in ["{", "{}", r#"{"role": "admin"}"#] {
        for person in [&*grace_id, &nobody, NOBODY] {
            let answer = change(&mut ada, &project, person, body).await?;
            let expected = (400, "invalid_request".to_owned());
            assert_eq!(refusal(&answer), expected, "{person} {body}");
        }
    }
    for (method, path) in [
        ("GET", &path),
        ("PUT", &path),
        ("DELETE", &path),
        ("POST", &people_path(&project)),
    ] {
        let answer = ada.send_body(method, path, Some(&own), good).await?;
        let expected = (405, "method_not_allowed".to_owned());
        assert_eq!(refusal(&answer), expected, "{method} {path}");
    }
    assert_eq!(role_rows(&install).await?, [""; 0]);
    assert_eq!(entries(&install).await?, [""; 0]);

    // The same request with nothing wrong passes, so each refusal had its own cause.
    let given = ada.send_body("PATCH", &path, Some(&own), good).await?;
    assert_eq!(given.status, 204, "{given:?}");
    assert_eq!(role_rows(&install).await?.len(), 1);
    end(install, &[&ada, &grace], &[ADA, GRACE]).await
}
