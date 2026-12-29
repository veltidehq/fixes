//! A Plugin gives Signals, and Fixes checks each one and adds the Source and the kind.

use serde_json::json;

use super::{MIB, Server, connection, event, title};
use crate::plugins::tests::{smallest, with};
use crate::plugins::{Fault, Kind, Refusal};

#[tokio::test]
async fn a_plugin_turns_an_event_into_a_signal() {
    let server = Server::new().await;
    let connection = connection("github", Kind::Issue);
    let headers = [("x-event", "issues"), ("x-id", "é"), ("x-event", "")];
    let event = event(&headers, "signal CSV export 🦀 returns \"500\"");

    let answer = server
        .sandbox
        .read_event(&server.plugin, &connection, &event)
        .await
        .unwrap();

    assert_eq!(answer.len(), 1);
    let received = answer.into_iter().next().unwrap().ok().unwrap();
    let content = json!({
        "format_version": "1.0",
        "key": "x-event=issues&x-id=é&x-event=",
        "title": "CSV export 🦀 returns \"500\"",
    });
    assert_eq!(received.signal.content(), &content);
    assert_eq!(received.connection, connection.id);
    assert_eq!(received.source, "github");
    assert_eq!(received.kind, Kind::Issue);
}

#[tokio::test]
async fn the_source_and_the_kind_come_from_the_connection() {
    let server = Server::new().await;
    for (source, kind) in [
        ("sentry", Kind::Error),
        ("grafana", Kind::Alert),
        ("github", Kind::Issue),
    ] {
        let connection = connection(source, kind);
        let answer = server.call_for(&connection, "signal a").await.unwrap();
        let received = answer.into_iter().next().unwrap().ok().unwrap();
        assert_eq!(received.connection, connection.id);
        assert_eq!((&*received.source, received.kind), (source, kind));
        assert_eq!(title(&received), "a");
    }
}

/// Three texts of the Plugin. The result has a title or a refusal for each.
async fn read(texts: [String; 3]) -> Vec<Result<String, Refusal>> {
    let body = format!("texts {}", texts.join("\n"));
    let answer = Server::new().await.call(body).await.unwrap();
    let results = answer.into_iter();
    results
        .map(|one| one.map(|received| title(&received)))
        .collect()
}

#[tokio::test]
async fn a_signal_that_names_its_source_or_kind_is_refused() {
    let named = |field| with(field, json!("alert")).to_string();
    let refusal = || Refusal::DoesNotMatch {
        place: String::new(),
        rule: "additionalProperties".to_owned(),
    };
    let texts = [
        named("source"),
        with("title", json!("a")).to_string(),
        named("kind"),
    ];
    let expected = [Err(refusal()), Ok("a".to_owned()), Err(refusal())];
    assert_eq!(read(texts).await, expected);
}

#[tokio::test]
async fn one_bad_signal_does_not_lose_the_others() {
    let good = |title| with("title", json!(title)).to_string();
    let refusal = Refusal::NotJson { line: 1, column: 1 };
    let expected = [Ok("first".to_owned()), Err(refusal), Ok("last".to_owned())];
    let texts = [good("first"), "hello".to_owned(), good("last")];
    assert_eq!(read(texts).await, expected);
}

#[tokio::test]
async fn an_event_can_give_no_signal() {
    let server = Server::new().await;
    assert!(server.call("texts").await.unwrap().is_empty());
    // Also here, so that an answer that is always empty does not pass.
    let one = format!("texts {}", smallest());
    assert_eq!(server.titles(one).await, ["CSV export returns 500"]);
}

#[tokio::test]
async fn an_event_that_the_plugin_cannot_read_is_a_fault() {
    let server = Server::new().await;
    // Bytes that are no text, so this also proves that a body can have any byte.
    for body in [&b"signal \xff"[..], b"", b"unknown"] {
        assert_eq!(server.call(body).await.err(), Some(Fault::Unreadable));
    }
    assert_eq!(server.titles("signal a").await, ["a"]);
}

#[tokio::test]
async fn nothing_stays_from_an_earlier_call() {
    let server = Server::new().await;
    for _ in 0..3 {
        assert_eq!(server.titles("count-calls").await, ["1"]);
    }
}

#[tokio::test]
async fn a_large_answer_below_the_limits_comes_back() {
    let server = Server::new().await;
    let texts = server.call("many-texts 1000").await.unwrap();
    assert_eq!(texts.len(), 1_000);

    // Each text has its own limit, which is much smaller than the one of the answer.
    let long = server.call(format!("long-text {}", 15 * MIB)).await;
    let refusals: Vec<_> = long.unwrap().into_iter().map(Result::err).collect();
    let (size, limit) = (15 * MIB, MIB);
    assert_eq!(refusals, [Some(Refusal::TooLarge { size, limit })]);
}

#[tokio::test]
async fn the_clock_and_the_random_numbers_are_real() {
    let server = Server::new().await;
    let now = || jiff::Timestamp::now().as_second();
    let before = now();
    let seconds: i64 = server.titles("clock").await.concat().parse().unwrap();
    assert!((before..=now()).contains(&seconds), "{seconds}");
    let first = server.titles("random").await;
    let second = server.titles("random").await;
    assert_eq!(first.len(), 2);
    for (one, other) in first.iter().zip(&second) {
        assert_ne!(one, other);
    }
}
