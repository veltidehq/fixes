//! The exact body of both requests for a token, and the refusal of a wider token.

use super::*;

const LIST_TOKEN: &str = "a-token-to-list-that-no-log-may-have";
const WORK_TOKEN: &str = "a-token-for-work-that-no-log-may-have";

/// What a case is, and how it changes the token.
type Case = (&'static str, fn(&mut Value));

/// A GitHub with one repository. `change` changes the token for it, or the token that lists.
async fn github(changes_the_list: bool, change: fn(&mut Value)) -> GitHub {
    GitHub::start(move |request| {
        let is_to_list = request.body["repository_ids"].is_null();
        match &*request.operation.replace("/api/v3", "") {
            "GET /app" => Reply::Json(200, json!({
                "id": 4101, "name": "Fixes", "html_url": "x", "owner": {"login": "acme"},
                "permissions": rights(),
            })),
            "GET /app/installations" => {
                Reply::Json(200, json!([{"id": 7, "account": {"login": "acme"}, "permissions": rights(), "suspended_at": null}]))
            }
            "GET /installation/repositories" => Reply::Json(200, json!({
                "total_count": 1, "repositories": [{"id": 70, "full_name": "acme/billing"}],
            })),
            _ => {
                let mut token = if is_to_list {
                    json!({"token": LIST_TOKEN, "permissions": {"metadata": "read"}, "repository_selection": "all"})
                } else {
                    json!({
                        "token": WORK_TOKEN,
                        "permissions": {"contents": "read", "metadata": "read"},
                        "repository_selection": "selected",
                        "repositories": [{"id": 70, "full_name": "acme/billing"}],
                    })
                };
                if is_to_list == changes_the_list {
                    change(&mut token);
                }
                Reply::Json(201, token)
            }
        }
    })
    .await
}

#[tokio::test]
async fn a_token_is_for_one_repository_and_the_rights_of_its_task() {
    let log = Log::default();
    let _guard = log.everything();
    let key = private_key();
    let github = github(false, |_| {}).await;
    let test = test_at(&github.address, &key).await;
    assert_eq!(test.reason, None);
    let received = github.received();
    let bodies: Vec<_> = received
        .iter()
        .filter(|one| one.operation.starts_with("POST"))
        .map(|one| &one.body)
        .collect();
    let expected = [
        json!({"permissions": {"metadata": "read"}}),
        json!({"repository_ids": [70], "permissions": {"contents": "read"}}),
    ];
    assert_eq!(bodies, expected.iter().collect::<Vec<_>>());

    let sent = credentials(&received);
    assert!(sent.iter().any(|one| one == LIST_TOKEN));
    let mut texts: Vec<_> = sent.iter().map(String::as_str).collect();
    texts.push(WORK_TOKEN);
    texts.extend(lines_of(&key));
    log.assert_has_none_of(&texts);
}

#[tokio::test]
async fn a_token_with_more_than_its_task_is_refused() {
    let too_wide = failed(Reason::TokenTooWide, Some(201));
    let of_work: [Case; 9] = [
        ("another repository", |token| {
            token["repositories"] = json!([{"id": 71, "full_name": "acme/x"}])
        }),
        ("one more repository", |token| {
            token["repositories"] = json!([
                {"id": 70, "full_name": "acme/billing"},
                {"id": 71, "full_name": "acme/x"},
            ])
        }),
        ("no repository", |token| token["repositories"] = json!([])),
        ("no word about repositories", |token| {
            token["repositories"] = Value::Null
        }),
        ("all repositories", |token| {
            token["repository_selection"] = json!("all")
        }),
        ("no word about the selection", |token| {
            token["repository_selection"] = Value::Null
        }),
        ("write", |token| {
            token["permissions"]["contents"] = json!("write")
        }),
        ("another right", |token| {
            token["permissions"]["workflows"] = json!("read")
        }),
        ("more metadata", |token| {
            token["permissions"]["metadata"] = json!("write")
        }),
    ];
    for (case, change) in of_work {
        let github = github(false, change).await;
        assert_eq!(
            test_at(&github.address, &private_key()).await,
            too_wide,
            "{case}"
        );
    }
    let to_list: [Case; 2] = [
        ("a right to list", |token| {
            token["permissions"]["contents"] = json!("read")
        }),
        ("more metadata to list", |token| {
            token["permissions"]["metadata"] = json!("admin")
        }),
    ];
    for (case, change) in to_list {
        let github = github(true, change).await;
        assert_eq!(
            test_at(&github.address, &private_key()).await,
            too_wide,
            "{case}"
        );
        let received = github.received();
        assert_eq!(received.len(), 3, "{case}: Fixes used the token");
    }
}
