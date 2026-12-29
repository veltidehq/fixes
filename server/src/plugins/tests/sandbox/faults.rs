//! A Plugin that uses too much or stops: the call ends with its exact fault, and the next call works.

use std::time::{Duration, Instant};

use wasmtime::Trap;

use super::programs::Component;
use super::{MIB, Server};
use crate::plugins::Fault;

const TIME: Duration = Duration::from_secs(5);

/// The fault of this call. The good event comes after it, because the server must continue.
async fn fault_of(server: &Server, body: &str) -> Option<Fault> {
    let fault = server.call(body).await.err();
    assert_eq!(server.titles("signal a").await, ["a"], "after {body}");
    fault
}

fn stopped(cause: impl ToString) -> Option<Fault> {
    let cause = cause.to_string();
    Some(Fault::Stopped { cause })
}

const WRONG_ANSWER: &str = "its answer or a call of WASI was wrong or too large";

#[tokio::test]
async fn too_much_memory_stops_the_call() {
    let server = Server::new().await;
    assert_eq!(server.titles("memory 48").await, ["48"]);
    let limit = 64 * MIB;
    let expected = Some(Fault::TooMuchMemory { limit });
    assert_eq!(fault_of(&server, "memory 1000000").await, expected);
}

#[tokio::test]
async fn a_plugin_that_counts_without_end_is_stopped_after_five_seconds() {
    let server = Server::new().await;
    assert_stopped_in_time(&server, "count").await;
    assert_eq!(server.titles("signal a").await, ["a"]);
}

#[tokio::test]
async fn a_plugin_that_only_waits_is_stopped_after_five_seconds() {
    let server = Server::new().await;
    assert_stopped_in_time(&server, "sleep").await;
    assert_eq!(server.titles("signal a").await, ["a"]);
}

/// A module can run code before the first call.
#[tokio::test]
async fn a_start_without_end_is_stopped_after_five_seconds() {
    let endless = "(func $endless (loop (br 0))) (start $endless)";
    let mut server = Server::with(Component::with_inside(endless)).await;
    assert_stopped_in_time(&server, "").await;
    let good = Component::default().program();
    server.plugin = server.sandbox.load(good).await.unwrap();
    assert!(server.call("").await.unwrap().is_empty());
}

#[track_caller]
fn assert_five_seconds(time: Duration) {
    // The upper limit is wide, because other tests use the same processors.
    assert!((TIME..TIME * 3).contains(&time), "{time:?}");
}

async fn assert_stopped_in_time(server: &Server, body: &str) {
    let start = Instant::now();
    let fault = server.call(body).await.err();
    assert_eq!(fault, Some(Fault::TooMuchTime { limit: TIME }));
    assert_five_seconds(start.elapsed());
}

/// More faults than calls at one time, so each one must also give its place back.
#[tokio::test]
async fn a_plugin_that_stops_is_a_fault_with_its_cause() {
    let server = Server::new().await;
    let ended = "it ended itself";
    let cases = [
        ("panic a", stopped(Trap::UnreachableCodeReached)),
        ("exit 0", stopped(ended)),
        ("exit 1", stopped(ended)),
        ("recurse", stopped(Trap::StackOverflow)),
        // 16 MiB is the limit of a copy, and the place of the text in the list counts too.
        ("long-text 16777216", stopped(WRONG_ANSWER)),
        (
            "many-texts 1001",
            Some(Fault::TooManySignals { limit: 1_000 }),
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(fault_of(&server, body).await, expected, "{body}");
    }
}

/// The Plugin needs only 2 MB for this answer, and a copy of each text would need 100 GB.
/// The answer is at 32, with the place of its list at 36 and the length at 40.
#[tokio::test]
async fn many_texts_at_one_place_are_stopped_before_the_copy() {
    let read = "(local $entry i32)
        (local.set $entry (i32.const 1048576))
        (loop
          (i32.store (local.get $entry) (i32.const 2000000))
          (i32.store offset=4 (local.get $entry) (i32.const 1000000))
          (local.set $entry (i32.add (local.get $entry) (i32.const 8)))
          (br_if 0 (i32.lt_u (local.get $entry) (i32.const 1848576))))
        (i32.store (i32.const 36) (i32.const 1048576))
        (i32.store (i32.const 40) (i32.const 100000))
        i32.const 32";
    let program = Component {
        memory: "64",
        read,
        ..Component::default()
    };
    let server = Server::with(program.program()).await;
    assert_eq!(server.call("").await.err(), stopped(WRONG_ANSWER));
}

/// The server holds each timer, so its memory grows with them. A timer and its handle are two things.
#[tokio::test]
async fn a_plugin_holds_at_most_1000_things_of_the_server() {
    let clock = r#"(import "wasi:io/poll@0.2.0" (instance $poll (export "pollable" (type $timer (sub resource)))))
      (alias export $poll "pollable" (type $timer))
      (import "wasi:clocks/monotonic-clock@0.2.0" (instance $clock
        (alias outer 1 $timer (type $outer)) (export "pollable" (type $timer (eq $outer)))
        (export "subscribe-duration" (func (param "when" u64) (result (own $timer))))))
      (core func $wait (canon lower (func $clock "subscribe-duration")))"#;
    let program = Component {
        outside: clock.to_owned(),
        inside: r#"(import "clock" "wait" (func $wait (param i64) (result i32)))"#.to_owned(),
        with: r#"(with "clock" (instance (export "wait" (func $wait))))"#,
        // The length of the body is the number of timers.
        read: "(loop
          (drop (call $wait (i64.const 1)))
          (local.set 3 (i32.sub (local.get 3) (i32.const 1)))
          (br_if 0 (local.get 3)))
        i32.const 32",
        ..Component::default()
    };
    let server = Server::with(program.program()).await;
    assert!(server.call([0; 500]).await.unwrap().is_empty());
    assert_eq!(server.call([0; 501]).await.err(), stopped(WRONG_ANSWER));
    assert!(server.call([0; 500]).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_plugin_holds_at_most_100_000_handles_of_its_own() {
    let program = Component {
        outside: "(type $thing (resource (rep i32))) (core func $new (canon resource.new $thing))"
            .to_owned(),
        // The length of the body is the number of handles.
        memory: "4",
        inside: r#"(import "own" "new" (func $new (param i32) (result i32)))"#.to_owned(),
        with: r#"(with "own" (instance (export "new" (func $new))))"#,
        read: "(loop
          (drop (call $new (i32.const 1)))
          (local.set 3 (i32.sub (local.get 3) (i32.const 1)))
          (br_if 0 (local.get 3)))
        i32.const 32",
    };
    let server = Server::with(program.program()).await;
    assert!(server.call(vec![0; 100_000]).await.unwrap().is_empty());
    let fault = server.call(vec![0; 100_001]).await.err();
    assert_eq!(fault, stopped(WRONG_ANSWER));
}

/// One level needs 32 bytes, which depends on the compiler. So both depths have some distance from the limit.
#[tokio::test]
async fn the_calls_inside_a_plugin_have_512_kibibytes() {
    let deep = "(func $deep (param i32)
        (if (local.get 0) (then (call $deep (i32.sub (local.get 0) (i32.const 1))))))";
    let program = Component {
        memory: "64",
        inside: deep.to_owned(),
        // The length of the body is the depth.
        read: "(call $deep (local.get 3)) i32.const 32",
        ..Component::default()
    };
    let server = Server::with(program.program()).await;
    assert!(server.call([0; 14_000]).await.unwrap().is_empty());
    let fault = server.call([0; 18_000]).await.err();
    assert_eq!(fault, stopped(Trap::StackOverflow));
}

#[tokio::test]
async fn a_plugin_gets_at_most_64_kibibytes_of_random_numbers_at_one_time() {
    let server = Server::new().await;
    assert_eq!(server.titles("random-bytes 65536").await, ["65536"]);
    let fault = fault_of(&server, "random-bytes 65537").await;
    assert_eq!(fault, stopped(WRONG_ANSWER));
}
