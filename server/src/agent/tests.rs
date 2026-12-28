//! Tests of the model endpoint without a database: a stand-in endpoint for a pass and each reason.

mod endpoint;
mod reasons;
mod requests;
mod tls;

use serde_json::{Value, json};

use super::change::{Fields, ModelChange};
use super::connection_test::{ModelTest, Reason};
use super::settings::{Connection, ModelSettings};
use super::*;

const KEY: &str = "do-not-show-this-model-key";
const MODEL: &str = "team-model-high";

/// Each reason. The compiler refuses a new one that is not here.
const REASONS: [Reason; 11] = {
    use Reason::*;
    const fn is_listed(reason: Reason) {
        match reason {
            NoAnswerInTime | CertificateOrTls | NoConnection | Redirect | KeyRefused | NotFound
            | TooManyRequests | RequestRefused | EndpointFailed | AnswerNotReadable
            | NoToolCall => {}
        }
    }
    is_listed(NoToolCall);
    [
        NoAnswerInTime,
        CertificateOrTls,
        NoConnection,
        Redirect,
        KeyRefused,
        NotFound,
        TooManyRequests,
        RequestRefused,
        EndpointFailed,
        AnswerNotReadable,
        NoToolCall,
    ]
};

/// Reads a change as a request has it.
fn read(change: &Value) -> Result<ModelChange, Error> {
    let fields: Fields = serde_json::from_value(change.clone()).unwrap();
    ModelChange::read(fields)
}

/// Runs the test as the operation does it.
async fn test(address: &str) -> ModelTest {
    let change = read(&json!({"address": address, "model": MODEL, "key": KEY})).unwrap();
    let key = change.key.unwrap();
    let test = connection_test::run(&change.endpoint, &change.model, &key).await;
    test.unwrap()
}

fn failed(reason: Reason, status: Option<u16>) -> ModelTest {
    ModelTest {
        reason: Some(reason),
        status,
    }
}

/// One value of each answer for each schema of the contract, for the test that compares the fields.
pub fn answer_examples() -> Vec<(&'static str, Value)> {
    let connection = Connection {
        address: "https://models.example/v1".to_owned(),
        model: MODEL.to_owned(),
        key_saved_at: "2026-12-23T09:12:00.000000Z".to_owned(),
        key_saved_by: "Ada Lovelace".to_owned(),
        is_key_usable: true,
    };
    let settings = [None, Some(connection)].map(|connection| ModelSettings { connection });
    let pass = ModelTest {
        reason: None,
        status: Some(200),
    };
    let tests = REASONS.map(|reason| failed(reason, None));
    let settings = settings.iter().map(|one| ("ModelSettings", json!(one)));
    let tests = tests.iter().chain([&pass]);
    settings
        .chain(tests.map(|one| ("ModelTest", json!(one))))
        .collect()
}

#[test]
fn a_change_loses_the_spaces_around_it_and_the_slash_at_its_end() {
    for address in [
        "https://models.example/v1",
        " https://models.example/v1/ ",
        "\thttps://models.example/v1//\n",
        "https://models.example/v1 /",
    ] {
        let change = json!({"address": address, "model": " a model\t", "key": "\n a key "});
        let change = read(&change).ok().unwrap();
        assert_eq!(change.address, "https://models.example/v1");
        let endpoint = "https://models.example/v1/chat/completions";
        assert_eq!(change.endpoint.as_str(), endpoint);
        assert_eq!(change.model, "a model");
        assert_eq!(change.key.as_deref(), Some("a key"));
    }
    // The text of the address stays as it is, because a saved key belongs to exactly this text.
    let change = json!({"address": "https://Models.example:443", "model": "m"});
    let change = read(&change).ok().unwrap();
    assert_eq!(change.address, "https://Models.example:443");
    assert!(change.key.is_none());
}

#[test]
fn a_value_that_fixes_cannot_use_is_refused() {
    let good = json!({"address": "https://models.example/v1", "model": MODEL, "key": KEY});
    assert!(read(&good).is_ok());
    let long = |length: usize| "ä".repeat(length);
    for (field, value) in [
        ("other", "x".to_owned()),
        ("address", " ".to_owned()),
        ("address", format!("https://a.example/{}", long(2_000))),
        // The parser of an address drops a line break, so the text would not be the address.
        ("address", "https://models.\nexample/v1".to_owned()),
        ("model", String::new()),
        ("model", long(2_001)),
        // PostgreSQL cannot keep it.
        ("model", "a\u{0}model".to_owned()),
        ("key", "\t".to_owned()),
        ("key", "k".repeat(8_001)),
        ("key", format!("{KEY}\r\nX-Other: 1")),
        ("key", format!("{KEY}ä")),
    ] {
        let mut change = good.clone();
        change[field] = json!(value);
        let refused = read(&change).err();
        assert!(matches!(refused, Some(Error::InvalidRequest)), "{field}");
    }
    let mut longest = good.clone();
    longest["model"] = json!(format!(" {} ", long(2_000)));
    longest["key"] = json!("k".repeat(8_000));
    assert!(read(&longest).is_ok());
    for field in ["address", "model"] {
        let mut change = good.clone();
        change.as_object_mut().unwrap().remove(field);
        let refused = read(&change).err();
        assert!(matches!(refused, Some(Error::InvalidRequest)), "{field}");
    }
}

#[test]
fn an_address_against_the_rule_is_not_permitted() {
    for address in [
        "http://models.example/v1",
        "http://127.0.0.1.example/v1",
        "ftp://127.0.0.1/v1",
        "models.example/v1",
        "/",
        "https://",
        "https://name@models.example/v1",
        "https://name:hidden@models.example/v1",
        "https://models.example/v1?",
        "https://models.example/v1?x=1",
        "https://models.example/v1#x",
    ] {
        let refused = read(&json!({"address": address, "model": MODEL, "key": KEY})).err();
        assert!(
            matches!(refused, Some(Error::AddressNotPermitted)),
            "{address}"
        );
    }
}

#[test]
fn an_error_of_the_database_keeps_no_text_of_the_library() {
    for (error, expected) in [
        (
            sqlx::Error::Protocol(KEY.into()),
            "database: the connection failed",
        ),
        (
            sqlx::Error::RowNotFound,
            "database: a row that must exist is missing",
        ),
    ] {
        let error = Error::from(secrets::Error::from(error));
        assert_eq!(error.to_string(), expected);
    }
}
