//! The result of the connection test: the repositories of each installation, the limit, and a suspended account.

use serde_json::{Value, json};

use super::github::{APP, GitHub, INSTALLATIONS, REPOSITORIES, TOKEN};
use super::{connect, end, test, tested};
use crate::people_access::signed_in;
use crate::{ADA, TestResult, install};

/// Names in the same order for GitHub and for the alphabet.
fn names(account: &str, count: usize) -> Vec<String> {
    let numbers = 1..=count;
    numbers
        .map(|number| format!("{account}/service-{number:04}"))
        .collect()
}

fn sorted(names: &Value) -> Vec<String> {
    let names = names.as_array().into_iter().flatten();
    let mut names: Vec<_> = names.filter_map(Value::as_str).map(str::to_owned).collect();
    names.sort_unstable();
    names
}

#[tokio::test]
async fn container_the_test_names_the_repositories_that_the_app_can_reach() -> TestResult {
    let install = install("github_test", "ada@example.com").await?;
    let (mut ada, _) = signed_in(&install, ADA).await?;
    let github = GitHub::start().await?;
    connect(&mut ada, &github).await?;

    // Nobody installed the App yet: no failure, and no repository.
    let nothing = json!({
        "reason": null,
        "status": null,
        "repositories": [],
        "repository_count": 0,
        "suspended_accounts": [],
    });
    let mut first = tested(&test(&mut ada).await?)?;
    first["status"] = Value::Null;
    assert_eq!(first, nothing);
    assert!(github.received_for(TOKEN).is_empty(), "a token for nothing");

    // Three pages of one account, and one account that is suspended.
    let of_acme = names("acme", 205);
    github.install("old-account", true, &names("old-account", 3));
    github.install("acme", false, &of_acme);
    let answer = test(&mut ada).await?;
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let body = tested(&answer)?;
    assert_eq!(body["reason"], Value::Null, "{body}");
    assert_eq!(sorted(&body["repositories"]), of_acme);
    assert_eq!(body["repository_count"], 205);
    assert_eq!(body["suspended_accounts"], json!(["old-account"]));
    let tokens = github.received_for(TOKEN);
    assert!(!tokens.is_empty(), "no token");
    for token in tokens {
        // The installation of the suspended account is 701.
        assert_eq!(token.path, "/app/installations/702/access_tokens");
    }
    for operation in [APP, INSTALLATIONS, REPOSITORIES] {
        assert!(!github.received_for(operation).is_empty(), "{operation}");
    }

    // The two accounts together: Fixes reads 1,000 at most, and says how many there are.
    github.install("beta", false, &names("beta", 850));
    let body = tested(&test(&mut ada).await?)?;
    assert_eq!(body["reason"], Value::Null, "{body}");
    assert_eq!(sorted(&body["repositories"]).len(), 1000);
    assert_eq!(body["repository_count"], 1055);
    end(install, &github, &[&ada], &[ADA]).await
}
