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
    assert_stopped_in_time(&Server::new().await, "count").await;
}

#[tokio::test]
async fn a_plugin_that_only_waits_is_stopped_after_five_seconds() {
    assert_stopped_in_time(&Server::new().await, "sleep").await;
}

/// A module can run code before the first call.
#[tokio::test]
async fn a_start_without_end_is_stopped_after_five_seconds() {
    let endless = "(func $endless (loop (br 0))) (start $endless)";
    let server = Server::with(Component::with_inside(endless)).await;
    assert_stopped_in_time(&server, "").await;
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
        ("long-text 20000000", stopped(WRONG_ANSWER)),
        (
            "many-texts 1001",
            Some(Fault::TooManySignals {
                count: 1_001,
                limit: 1_000,
            }),
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(fault_of(&server, body).await, expected, "{body}");
    }
}

/// The Plugin needs only 2 MB for this answer, and a copy of each text would need 100 GB.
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
