//! The lookup of one repository: by its name and by its ID, the exact request, a wider token and each reason.

use std::time::Duration;

use tokio::time::Instant;

use super::super::repository::{Found, look_up};
use super::*;

const TOKEN: &str = "a-token-of-a-lookup-that-no-log-may-have";

fn name(text: &str) -> RepositoryName {
    RepositoryName::read(text).unwrap()
}

fn known(github: &GitHub, id: i64) -> Known {
    let address = github.address.clone();
    Known { address, id }
}

async fn found(address: &str, lookup: Lookup<'_>) -> Found {
    let app = UsableApp {
        id: 4101,
        address: address.to_owned(),
        private_key: private_key(),
    };
    look_up(app, lookup).await.unwrap()
}

fn stopped(reason: Reason, status: Option<u16>) -> Found {
    Err(Stopped::by(reason, status))
}

/// What a case is, and how it changes the token.
type Case = (&'static str, fn(&mut Value));

/// One installation. Its ID is the place in the list, from 1 on.
#[derive(Clone, Copy)]
struct Installed {
    owner: &'static str,
    is_suspended: bool,
    has_each_right: bool,
    /// The ID and the full name of its one repository.
    repository: (u64, &'static str),
}

const GOOD: Installed = Installed {
    owner: "Acme",
    is_suspended: false,
    has_each_right: true,
    repository: (70, "Acme/Billing"),
};
const SUSPENDED: Installed = Installed {
    owner: "acme",
    is_suspended: true,
    // It did not accept the newest right either, and the reason is still the suspension.
    has_each_right: false,
    ..GOOD
};
const WITHOUT_RIGHTS: Installed = Installed {
    owner: "acme",
    has_each_right: false,
    ..GOOD
};
const WITH_ANOTHER_REPOSITORY: Installed = Installed {
    owner: "acme",
    repository: (71, "acme/other"),
    ..GOOD
};

/// A GitHub with these installations. `change` changes each token.
async fn github(installed: &'static [Installed], change: fn(&mut Value)) -> GitHub {
    GitHub::start(move |request| {
        let path = request.operation.replace("/api/v3", "");
        if path == "GET /app/installations" {
            let numbered = installed.iter().enumerate();
            let all = numbered.map(|(place, one)| {
                let mut accepted = rights();
                if !one.has_each_right {
                    accepted["issues"] = json!("read");
                }
                json!({
                    "id": place + 1, "account": {"login": one.owner}, "permissions": accepted,
                    "suspended_at": one.is_suspended.then_some("2026-12-01T08:00:00Z"),
                })
            });
            return Reply::Json(200, all.collect());
        }
        let number: usize = path
            .strip_prefix("POST /app/installations/")
            .and_then(|rest| rest.strip_suffix("/access_tokens"))
            .unwrap_or_else(|| panic!("{path}"))
            .parse()
            .unwrap();
        let (id, full_name) = installed[number - 1].repository;
        let short = full_name.split('/').nth(1).unwrap();
        let is_named = request.body["repositories"][0]
            .as_str()
            .is_some_and(|asked| asked.eq_ignore_ascii_case(short));
        if !is_named && request.body["repository_ids"] != json!([id]) {
            return Reply::Json(422, json!({"message": TEXT}));
        }
        let mut token = json!({
            "token": TOKEN,
            "permissions": {"contents": "read", "metadata": "read"},
            "repository_selection": "selected",
            "repositories": [{"id": id, "full_name": full_name}],
        });
        change(&mut token);
        Reply::Json(201, token)
    })
    .await
}

fn requests(github: &GitHub) -> Vec<(String, Value)> {
    let received = github.received().into_iter();
    received.map(|one| (one.operation, one.body)).collect()
}

#[tokio::test]
async fn a_lookup_is_one_token_for_exactly_this_repository() {
    static INSTALLED: [Installed; 1] = [GOOD];
    let log = Log::default();
    let _guard = log.everything();
    let github = github(&INSTALLED, |_| {}).await;
    let expected = || Ok((known(&github, 70), name("Acme/Billing")));
    let list = ("GET /api/v3/app/installations".to_owned(), Value::Null);
    let token = |body| {
        let path = "POST /api/v3/app/installations/1/access_tokens";
        (path.to_owned(), body)
    };
    let rights = json!({"contents": "read"});

    // Capital letters do not matter, and the answer has the name as GitHub writes it.
    let by_name = found(&github.address, Lookup::Name(&name("aCME/bILLING"))).await;
    assert_eq!(by_name, expected());
    let of_name = token(json!({"repositories": ["bILLING"], "permissions": rights}));
    assert_eq!(requests(&github), [list.clone(), of_name.clone()]);

    let by_id = found(&github.address, Lookup::Known(&known(&github, 70))).await;
    assert_eq!(by_id, expected());
    let of_id = token(json!({"repository_ids": [70], "permissions": rights}));
    assert_eq!(requests(&github), [list.clone(), of_name, list, of_id]);

    let sent = credentials(&github.received());
    let mut texts: Vec<_> = sent.iter().map(String::as_str).collect();
    texts.push(TOKEN);
    log.assert_has_none_of(&texts);
}

#[tokio::test]
async fn a_token_that_covers_more_or_something_else_is_refused() {
    static INSTALLED: [Installed; 1] = [GOOD];
    let changes: [Case; 8] = [
        ("one more repository", |token| {
            token["repositories"] = json!([
                {"id": 70, "full_name": "Acme/Billing"}, {"id": 71, "full_name": "Acme/x"},
            ]);
        }),
        ("another repository", |token| {
            token["repositories"] = json!([{"id": 71, "full_name": "Acme/x"}]);
        }),
        ("the same name of another owner, with another ID", |token| {
            token["repositories"] = json!([{"id": 71, "full_name": "evil/Billing"}]);
        }),
        ("no repository", |token| token["repositories"] = json!([])),
        ("no word about repositories", |token| {
            token["repositories"] = Value::Null;
        }),
        ("all repositories", |token| {
            token["repository_selection"] = json!("all");
        }),
        ("write", |token| {
            token["permissions"]["contents"] = json!("write");
        }),
        ("another right", |token| {
            token["permissions"]["issues"] = json!("read");
        }),
    ];
    for (case, change) in changes {
        let github = github(&INSTALLED, change).await;
        for lookup in [
            Lookup::Name(&name("acme/billing")),
            Lookup::Known(&known(&github, 70)),
        ] {
            let refused = found(&github.address, lookup).await;
            assert_eq!(refused, stopped(Reason::TokenTooWide, Some(201)), "{case}");
        }
    }
}

/// The page makes an address of the name, and PostgreSQL keeps the ID in 64 bits with a sign.
#[tokio::test]
async fn a_name_or_an_id_that_fixes_cannot_use_is_not_readable() {
    static INSTALLED: [Installed; 1] = [GOOD];
    static LARGE: [Installed; 1] = [Installed {
        repository: (u64::MAX, "Acme/Billing"),
        ..GOOD
    }];
    let not_readable = stopped(Reason::AnswerNotReadable, None);
    let changed = github(&INSTALLED, |token| {
        token["repositories"][0]["full_name"] = json!("Acme/<b>?x");
    })
    .await;
    let by_id = Lookup::Known(&known(&changed, 70));
    assert_eq!(found(&changed.address, by_id).await, not_readable);
    let large = github(&LARGE, |_| {}).await;
    let by_name = found(&large.address, Lookup::Name(&name("acme/billing"))).await;
    assert_eq!(by_name, not_readable);
}

/// By the name, only the installation of the owner counts. By the ID, each one can have the repository after a move.
#[tokio::test]
async fn each_installation_that_can_have_the_repository_is_tried() {
    static NOBODY: [Installed; 0] = [];
    static OF_ANOTHER_OWNER: [Installed; 1] = [Installed {
        owner: "acme-2",
        ..GOOD
    }];
    static ALL: [Installed; 4] = [SUSPENDED, WITHOUT_RIGHTS, WITH_ANOTHER_REPOSITORY, GOOD];
    static WITHOUT_A_PASS: [Installed; 3] = [WITH_ANOTHER_REPOSITORY, SUSPENDED, WITHOUT_RIGHTS];
    static TWO: [Installed; 2] = [WITH_ANOTHER_REPOSITORY, SUSPENDED];
    static ONE: [Installed; 1] = [WITH_ANOTHER_REPOSITORY];
    static ONLY_SUSPENDED: [Installed; 1] = [SUSPENDED];

    let not_reached = |status| stopped(Reason::RepositoryNotReached, status);
    let without_rights = || stopped(Reason::PermissionsMissing, Some(200));
    let suspended = || stopped(Reason::AppSuspended, None);
    // The number of tokens that Fixes asks for by the name and by the ID.
    for (case, installed, by_name, by_id, tokens) in [
        (
            "nobody",
            &NOBODY[..],
            not_reached(None),
            not_reached(None),
            [0, 0],
        ),
        (
            "another owner",
            &OF_ANOTHER_OWNER,
            not_reached(None),
            Ok(pass()),
            [0, 1],
        ),
        ("all", &ALL, Ok(pass()), Ok(pass()), [2, 2]),
        (
            "no pass",
            &WITHOUT_A_PASS,
            without_rights(),
            without_rights(),
            [1, 1],
        ),
        ("two", &TWO, suspended(), suspended(), [1, 1]),
        (
            "one",
            &ONE,
            not_reached(Some(422)),
            not_reached(Some(422)),
            [1, 1],
        ),
        (
            "only suspended",
            &ONLY_SUSPENDED,
            suspended(),
            suspended(),
            [0, 0],
        ),
    ] {
        let github = github(installed, |_| {}).await;
        // The address of a pass is known only now.
        let whole = |found: Found| {
            found.map(|(one, name)| {
                let address = github.address.clone();
                (Known { address, ..one }, name)
            })
        };
        let answer = found(&github.address, Lookup::Name(&name("acme/billing"))).await;
        assert_eq!(answer, whole(by_name), "{case} by name");
        let count = || {
            let received = github.received();
            let tokens = received
                .iter()
                .filter(|one| one.operation.starts_with("POST"));
            tokens.count()
        };
        let of_name = count();
        let answer = found(&github.address, Lookup::Known(&known(&github, 70))).await;
        assert_eq!(answer, whole(by_id), "{case} by ID");
        assert_eq!([of_name, count() - of_name], tokens, "{case}");
    }
}

/// The repository of `GOOD`, still without the address of its GitHub.
fn pass() -> (Known, RepositoryName) {
    let address = String::new();
    (Known { address, id: 70 }, name("Acme/Billing"))
}

/// Another GitHub server can have another repository with the same ID.
#[tokio::test]
async fn an_app_of_another_address_gets_no_request() {
    static INSTALLED: [Installed; 1] = [GOOD];
    let github = github(&INSTALLED, |_| {}).await;
    let elsewhere = Known {
        address: "https://github.com".to_owned(),
        id: 70,
    };
    let answer = found(&github.address, Lookup::Known(&elsewhere)).await;
    assert_eq!(answer, stopped(Reason::RepositoryNotReached, None));
    assert!(github.received().is_empty());
}

/// A failure of GitHub keeps the reason and the status that it has in the test of the panel.
#[tokio::test]
async fn a_failure_of_github_ends_the_lookup() {
    for (status, reason) in [
        (302, Reason::Redirect),
        (401, Reason::KeyRefused),
        (403, Reason::RequestRefused),
        (404, Reason::NotFound),
        (429, Reason::TooManyRequests),
        (500, Reason::GithubFailed),
    ] {
        for is_token in [false, true] {
            let github = GitHub::start(move |request| {
                let is_list = request.operation.ends_with("/installations");
                if is_token && is_list {
                    let one = |id| {
                        json!({
                            "id": id, "account": {"login": "acme"}, "permissions": rights(),
                            "suspended_at": null,
                        })
                    };
                    return Reply::Json(200, json!([one(1), one(2)]));
                }
                Reply::Text(status, "x-none", "0", TEXT.to_owned())
            })
            .await;
            let answer = found(&github.address, Lookup::Known(&known(&github, 70))).await;
            assert_eq!(answer, stopped(reason, Some(status)), "{status} {is_token}");
            // A 403 and a 404 are about one account, so Fixes also asks for the other one.
            let expected = match (is_token, status) {
                (false, _) => 1,
                (true, 403 | 404) => 3,
                (true, _) => 2,
            };
            assert_eq!(github.received().len(), expected, "{status} {is_token}");
        }
    }
    // Only the refusal of a token says that the App does not have the repository.
    let github = GitHub::start(|_| Reply::Json(422, json!({}))).await;
    let answer = found(&github.address, Lookup::Name(&name("acme/billing"))).await;
    assert_eq!(answer, stopped(Reason::RequestRefused, Some(422)));
}

/// An account that has nothing to do with the repository must not decide the result.
#[tokio::test]
async fn a_refusal_of_one_account_does_not_hide_the_repository_of_the_next_one() {
    let refusals: [fn() -> Reply; 3] = [
        || Reply::Json(403, json!({})),
        || Reply::Json(404, json!({})),
        // A token for everything.
        || {
            let rights = json!({"contents": "read", "metadata": "read"});
            Reply::Json(
                201,
                json!({"token": TOKEN, "permissions": rights, "repository_selection": "all"}),
            )
        },
    ];
    let reasons = [
        Reason::RequestRefused,
        Reason::NotFound,
        Reason::TokenTooWide,
    ];
    for (refusal, reason) in refusals.into_iter().zip(reasons) {
        for has_repository in [true, false] {
            let github = GitHub::start(move |request| {
                let one = |id: u64, owner: &str| {
                    json!({
                        "id": id, "account": {"login": owner}, "permissions": rights(),
                        "suspended_at": null,
                    })
                };
                match &*request.operation.replace("/api/v3/app/installations", "") {
                    "GET " => Reply::Json(200, json!([one(1, "other"), one(2, "acme")])),
                    "POST /1/access_tokens" => refusal(),
                    _ if !has_repository => Reply::Json(422, json!({})),
                    _ => Reply::Json(
                        201,
                        json!({
                            "token": TOKEN, "permissions": {"contents": "read", "metadata": "read"},
                            "repository_selection": "selected",
                            "repositories": [{"id": 70, "full_name": "acme/billing"}],
                        }),
                    ),
                }
            })
            .await;
            let answer = found(&github.address, Lookup::Known(&known(&github, 70))).await;
            if has_repository {
                let expected = (known(&github, 70), name("acme/billing"));
                assert_eq!(answer, Ok(expected), "{reason:?}");
            } else {
                assert_eq!(answer.unwrap_err().reason, reason);
            }
        }
    }
}

/// Each answer is in time, and there is always one more installation.
#[tokio::test(start_paused = true)]
async fn a_whole_lookup_ends_after_30_s() {
    let github = GitHub::start(|_| {
        let one = |id: usize| {
            json!({
                "id": id, "account": {"login": "x"}, "permissions": rights(), "suspended_at": null,
            })
        };
        let page = Reply::Json(200, (0..100).map(one).collect());
        Reply::After(Duration::from_secs(9), page.into())
    })
    .await;
    let lookup = name("acme/billing");
    let begin = Instant::now();
    let answer = found(&github.address, Lookup::Name(&lookup)).await;
    assert_eq!(answer, stopped(Reason::NoAnswerInTime, None));
    let waited = begin.elapsed();
    assert!(waited >= Duration::from_secs(30), "{waited:?}");
    assert!(waited < Duration::from_secs(31), "{waited:?}");
}
