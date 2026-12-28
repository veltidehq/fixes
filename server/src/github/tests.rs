//! Tests of the GitHub module without a database: the form, each reason of a failure, and the tokens.

mod form;
mod limits;
mod log;
mod reasons;
mod repositories;
mod repository;
mod return_from_github;
mod stand_in;
mod tokens;

use serde_json::{Value, json};
use uuid::Uuid;

use super::calls::{Api, NewApp, base};
use super::connect::{Code, problem};
use super::failure::{Reason, Stopped};
use super::manifest::manifest;
use super::registration::Start;
use super::settings::{Connection, UsableApp};
use super::*;
use log::Log;
use stand_in::{GitHub, Received, Reply, half_an_answer, hangs_up, private_key};

/// A text that only GitHub has.
const TEXT: &str = "internal-text-of-github";

/// Each reason in the order of the contract. The compiler refuses a new one that is not here.
const OF_BOTH: [Reason; 11] = {
    use Reason::*;
    const fn is_listed(reason: Reason) {
        match reason {
            NoAnswerInTime | CertificateOrTls | NoConnection | Redirect | KeyRefused | NotFound
            | TooManyRequests | RequestRefused | GithubFailed | AnswerNotReadable
            | PermissionsMissing | NotSaved | TokenTooWide | AppSuspended
            | RepositoryNotReached => {}
        }
    }
    is_listed(PermissionsMissing);
    [
        NoAnswerInTime,
        CertificateOrTls,
        NoConnection,
        Redirect,
        KeyRefused,
        NotFound,
        TooManyRequests,
        RequestRefused,
        GithubFailed,
        AnswerNotReadable,
        PermissionsMissing,
    ]
};

/// The fields of a request, as the operations read them.
fn fields(body: &Value) -> Fields {
    serde_json::from_value(body.clone()).unwrap()
}

fn rights() -> Value {
    json!({"contents": "write", "issues": "write", "metadata": "read", "pull_requests": "write"})
}

/// The test of the panel for an App at `address`.
async fn test_at(address: &str, private_key: &str) -> GithubTest {
    let app = UsableApp {
        id: 4101,
        address: address.to_owned(),
        private_key: private_key.to_owned(),
    };
    connection_test::run(&app).await.unwrap()
}

/// The signature or the token of each request that has one.
fn credentials(received: &[Received]) -> Vec<String> {
    let headers = received
        .iter()
        .filter_map(|one| one.headers.get("authorization"));
    headers
        .map(|value| value.to_str().unwrap().replace("Bearer ", ""))
        .collect()
}

/// Each line of the key by itself, because a log can write the line breaks in another way.
fn lines_of(private_key: &str) -> impl Iterator<Item = &str> {
    let lines = private_key.lines();
    lines.filter(|line| line.len() >= 8 && !line.starts_with("-----"))
}

fn failed(reason: Reason, status: Option<u16>) -> GithubTest {
    GithubTest {
        reason: Some(reason),
        status,
        ..GithubTest::default()
    }
}

/// The text of an error of PostgreSQL can have data, so only a fixed text or a code goes to the log.
#[test]
fn a_database_error_keeps_its_text_for_itself() {
    let error = Error::from(sqlx::Error::Protocol(TEXT.to_owned()));
    assert_eq!(error.to_string(), "database: the connection failed");
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
pub fn answer_examples() -> Vec<(&'static str, Value)> {
    let connection = || Connection {
        address: "https://github.com".to_owned(),
        app_name: "Fixes acme".to_owned(),
        app_url: "https://github.com/apps/fixes-acme".to_owned(),
        owner: "acme".to_owned(),
        connected_at: "2026-12-23T09:12:00.000000Z".to_owned(),
        connected_by: "Ada Lovelace".to_owned(),
        is_key_usable: true,
    };
    let status = |reason| (reason == Reason::NotFound).then_some(404);
    let mut examples = vec![
        ("GithubRegistration", json!(Started { id: Uuid::now_v7() })),
        ("GithubSettings", json!(GithubSettings { connection: None })),
        (
            "GithubSettings",
            json!(GithubSettings {
                connection: Some(connection())
            }),
        ),
    ];
    for reason in OF_BOTH.into_iter().chain([Reason::NotSaved]) {
        let result = AppResult::from(Stopped::by(reason, status(reason)));
        examples.push(("GithubAppResult", json!(result)));
    }
    let connected = AppResult {
        connection: Some(connection()),
        reason: None,
        status: None,
    };
    examples.push(("GithubAppResult", json!(connected)));
    for reason in OF_BOTH.into_iter().chain([Reason::TokenTooWide]) {
        examples.push(("GithubTest", json!(failed(reason, status(reason)))));
    }
    let passed = GithubTest {
        repositories: vec!["acme/billing".to_owned()],
        repository_count: 1,
        suspended_accounts: vec!["old-account".to_owned()],
        ..GithubTest::default()
    };
    examples.push(("GithubTest", json!(passed)));
    examples
}
