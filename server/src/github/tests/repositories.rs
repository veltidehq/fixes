//! The repositories of a test: each page, the limit of 1,000, and a suspended account.

use super::*;

/// Installations with the number of their repositories. `None` is a suspended one.
async fn github(counts: &'static [Option<usize>]) -> GitHub {
    GitHub::start(move |request| {
        let path = request.operation.replace("/api/v3", "");
        let page = || request.query["page"].parse::<usize>().unwrap();
        let of_page = |all: usize| {
            assert_eq!(request.query["per_page"], "100");
            ((page() - 1) * 100..all).take(100)
        };
        if path == "GET /app" {
            return Reply::Json(200, json!({
                "id": 4101, "name": "Fixes", "html_url": "x", "owner": {"login": "acme"},
                "permissions": rights(),
            }));
        }
        if path == "GET /app/installations" {
            let one = |number: usize| json!({
                "id": number,
                "account": {"login": format!("account-{number}")},
                // A suspended account did not accept each right, and that is no failure.
                "permissions": if counts[number].is_some() { rights() } else { json!({}) },
                "suspended_at": counts[number].is_none().then_some("2026-12-01T08:00:00Z"),
            });
            return Reply::Json(200, of_page(counts.len()).map(one).collect());
        }
        if path == "GET /installation/repositories" {
            let token = request.headers["authorization"].to_str().unwrap();
            let number: usize = token.strip_prefix("Bearer list-").unwrap().parse().unwrap();
            let all = counts[number].unwrap();
            let one = |id: usize| json!({"id": number * 10_000 + id, "full_name": format!("a{number}/r{id}")});
            let repositories: Value = of_page(all).map(one).collect();
            return Reply::Json(200, json!({"total_count": all, "repositories": repositories}));
        }
        let number = path.split('/').nth(3).unwrap();
        let mut token = json!({"token": format!("list-{number}"), "permissions": {"metadata": "read"}});
        if let Some(ids) = request.body["repository_ids"].as_array() {
            token["repositories"] = json!([{"id": ids[0], "full_name": "a/r"}]);
            token["repository_selection"] = json!("selected");
            token["permissions"]["contents"] = json!("read");
        }
        Reply::Json(201, token)
    })
    .await
}

fn operations(github: &GitHub, part: &str) -> usize {
    let received = github.received();
    received
        .iter()
        .filter(|one| one.operation.contains(part))
        .count()
}

#[tokio::test]
async fn a_test_reads_each_page_and_names_the_suspended_accounts() {
    static COUNTS: [Option<usize>; 4] = [None, Some(0), Some(100), Some(101)];
    let github = github(&COUNTS).await;
    let test = test_at(&github.address, &private_key()).await;
    assert_eq!((test.reason, test.status), (None, None));
    assert_eq!(test.suspended_accounts, ["account-0"]);
    assert_eq!((test.repositories.len(), test.repository_count), (201, 201));
    assert_eq!(test.repositories.last().unwrap(), "a3/r100");
    // A full page has a page after it: one for the first account, two for each other one.
    assert_eq!(operations(&github, "/installation/repositories"), 5);
    assert_eq!(
        operations(&github, "/installations/0/"),
        0,
        "no token for a suspended account"
    );
    // One token to list each account, and one for the first repository.
    let received = github.received();
    let last = received.last().unwrap();
    assert_eq!(
        last.operation,
        "POST /api/v3/app/installations/2/access_tokens"
    );
    assert_eq!(last.body["repository_ids"], json!([20_000]));
}

#[tokio::test]
async fn a_test_names_1000_repositories_and_counts_all() {
    static COUNTS: [Option<usize>; 3] = [Some(950), Some(2_000), Some(30)];
    let github = github(&COUNTS).await;
    let test = test_at(&github.address, &private_key()).await;
    assert_eq!(test.reason, None);
    assert_eq!(
        (test.repositories.len(), test.repository_count),
        (1_000, 2_980)
    );
    assert_eq!(test.repositories.last().unwrap(), "a1/r49");
    // Ten pages of the first account, and then only the page with the count of each other one.
    assert_eq!(operations(&github, "/installation/repositories"), 12);
}

#[tokio::test]
async fn a_test_reads_each_page_of_the_installations_and_asks_for_no_token_without_one() {
    static SUSPENDED: [Option<usize>; 101] = [None; 101];
    let many = github(&SUSPENDED).await;
    let test = test_at(&many.address, &private_key()).await;
    assert_eq!((test.reason, test.suspended_accounts.len()), (None, 101));
    assert_eq!(operations(&many, "access_tokens"), 0);

    let nobody = github(&[]).await;
    let test = test_at(&nobody.address, &private_key()).await;
    assert_eq!(test, GithubTest::default());
    assert_eq!(nobody.received().len(), 2);
}
