//! Calls at the same time: four run, the others wait, and none holds up other work.
// NOTE: each test here has one worker thread, the default of `tokio::test`.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::task::yield_now;
use tokio::time::sleep;

use super::Server;
use super::programs::{Component, binary, test_plugin};
use crate::plugins::{Fault, Sandbox};

const TIME: Duration = Duration::from_secs(5);

/// The last call waits for two rounds of four. So its wait is longer than its own time, and it does not count.
#[tokio::test]
async fn a_fifth_call_waits_and_its_wait_does_not_count() {
    let server = Server::new().await;
    // Another Plugin, because all Plugins share the four places.
    let other = server.sandbox.load(test_plugin()).await.unwrap();
    let connection = super::connection("github", crate::plugins::Kind::Issue);
    let good = super::event(&[("x-id", "42")], "signal a");
    let endless = || async { server.call("count").await.err() };
    let start = Instant::now();
    let last = async {
        let answer = server.sandbox.read_event(&other, &connection, &good).await;
        let titles: Vec<_> = answer
            .unwrap()
            .into_iter()
            .map(|one| super::title(&one.ok().unwrap()))
            .collect();
        (titles, start.elapsed())
    };
    let (a, b, c, d, e, f, g, h, (titles, time)) = tokio::join!(
        biased;
        endless(),
        endless(),
        endless(),
        endless(),
        endless(),
        endless(),
        endless(),
        endless(),
        last
    );
    for fault in [a, b, c, d, e, f, g, h] {
        assert_eq!(fault, Some(Fault::TooMuchTime { limit: TIME }));
    }
    assert_eq!(titles, ["a"]);
    // After one round, more than four ran at one time. After four rounds, only two did.
    assert!((TIME * 2..TIME * 4).contains(&time), "{time:?}");
}

#[tokio::test]
async fn a_fourth_call_does_not_wait() {
    let server = Server::new().await;
    let endless = || async { server.call("count").await.err() };
    let start = Instant::now();
    let last = async { (server.titles("signal a").await, start.elapsed()) };
    let (a, b, c, (titles, time)) = tokio::join!(biased; endless(), endless(), endless(), last);
    for fault in [a, b, c] {
        assert_eq!(fault, Some(Fault::TooMuchTime { limit: TIME }));
    }
    assert_eq!(titles, ["a"]);
    assert!(time < TIME, "{time:?}");
}

/// The pool has places for four of the largest programs. A place too few would be a fault that blames the Plugin.
#[tokio::test]
async fn four_calls_of_the_largest_program_run_at_one_time() {
    let empty = "(core instance (instantiate $empty))".repeat(7);
    let program = Component {
        outside: format!("(core module $empty) {empty}"),
        memory: "1024",
        inside: "(table 20000 funcref)".repeat(8),
        read: "(loop (br 0)) unreachable",
        ..Component::default()
    };
    let server = Server::with(program.program()).await;
    let endless = || async { server.call("").await.err() };
    let start = Instant::now();
    let (a, b, c, d) = tokio::join!(endless(), endless(), endless(), endless());
    for fault in [a, b, c, d] {
        assert_eq!(fault, Some(Fault::TooMuchTime { limit: TIME }));
    }
    assert!(start.elapsed() < TIME * 2, "a call waited");
}

/// An answer of 16 MiB stays in memory during its check, so only four calls may have one.
#[tokio::test]
async fn a_call_keeps_its_place_until_the_check_of_its_answer_ends() {
    let server = Server::new().await;
    let ended = Cell::new(0);
    let long_check = || async {
        let texts = server.call("many-texts 1000").await.unwrap().len();
        ended.set(ended.get() + 1);
        texts
    };
    let last = async { (server.titles("signal a").await, ended.get()) };
    let (a, b, c, d, (titles, ended_before)) = tokio::join!(
        biased;
        long_check(),
        long_check(),
        long_check(),
        long_check(),
        last
    );
    assert_eq!([a, b, c, d], [1_000; 4]);
    assert_eq!(titles, ["a"]);
    assert!(ended_before >= 1, "the fifth call did not wait");
}

/// The calls are tasks of their own, as in the server. Tokio looks at its timers only when no task is ready.
#[tokio::test]
async fn other_work_goes_on_during_calls_without_end() {
    let server = Arc::new(Server::new().await);
    let endless = || {
        let server = server.clone();
        tokio::spawn(async move { server.call("count").await.err() })
    };
    let calls = [endless(), endless(), endless(), endless()];
    // When the calls hold up the timers, 40 of them need more than the 5 s of a call.
    for _ in 0..40 {
        sleep(Duration::from_millis(10)).await;
    }
    let is_going_on = calls.iter().all(|call| !call.is_finished());
    assert!(is_going_on, "the timers waited for the calls");
}

/// Wasmtime interrupts a loop and the start of a function, but not a call to the server. These copy 1 MiB each.
#[tokio::test]
async fn other_work_goes_on_during_calls_of_the_server_without_a_loop() {
    let output = r#"(import "wasi:io/error@0.2.0" (instance $io (export "error" (type (sub resource)))))
      (alias export $io "error" (type $error))
      (import "wasi:io/streams@0.2.0" (instance $streams
        (export "output-stream" (type $output (sub resource)))
        (alias outer 1 $error (type $outer)) (export "error" (type $error (eq $outer)))
        (type $cause (variant (case "last-operation-failed" (own $error)) (case "closed")))
        (export "stream-error" (type $stream-error (eq $cause)))
        (export "[method]output-stream.write" (func (param "self" (borrow $output)) (param "contents" (list u8))
          (result (result (error $stream-error)))))))
      (alias export $streams "output-stream" (type $output))
      (import "wasi:cli/stdout@0.2.0" (instance $stdout
        (alias outer 1 $output (type $outer)) (export "output-stream" (type $output (eq $outer)))
        (export "get-stdout" (func (result (own $output))))))
      (core module $store (memory (export "memory") 1024))
      (core instance $store (instantiate $store))
      (core func $open (canon lower (func $stdout "get-stdout")))
      (core func $write (canon lower (func $streams "[method]output-stream.write")
        (memory (core memory $store "memory"))))"#;
    let write = "(call $write (local.get 0) (i32.const 64) (i32.const 1048576) (i32.const 0))";
    let program = Component {
        outside: output.to_owned(),
        inside: format!(
            r#"(import "server" "memory" (memory 1024)) (import "server" "open" (func $open (result i32)))
              (import "server" "write" (func $write (param i32 i32 i32 i32)))
              (func $writes (param i32) {})"#,
            write.repeat(9_000)
        ),
        with: r#"(with "server" (instance (export "memory" (memory $store "memory"))
          (export "open" (func $open)) (export "write" (func $write))))"#,
        read: "(call $writes (call $open)) i32.const 32",
        ..Component::default()
    };
    // `write` needs the memory before the main module starts, so that module takes it from outside.
    let own_memory = r#"(memory (export "memory") 2)"#;
    let text = program.text();
    let text = text.replace(own_memory, r#"(export "memory" (memory 0))"#);
    let server = Server::with(binary(&text)).await;
    let mut turns = 0;
    let other_work = async {
        loop {
            turns += 1;
            yield_now().await;
        }
    };
    let fault = tokio::select! {
        biased;
        answer = server.call("") => answer.err(),
        () = other_work => unreachable!(),
    };
    assert_eq!(fault, Some(Fault::TooMuchTime { limit: TIME }));
    // A turn has 10 ms and the rest of a copy, so there are up to 500. With more, the call waits too often.
    assert!((50..=600).contains(&turns), "{turns} turns");
}

/// Four calls that go on would hold all places until their time ends.
#[tokio::test]
async fn a_call_that_nobody_waits_for_gives_its_place_back() {
    let server = Server::new().await;
    let endless = || server.call("count");
    tokio::select! {
        // The first poll of the calls takes the four places.
        biased;
        _ = async { tokio::join!(endless(), endless(), endless(), endless()) } => panic!("the calls ended"),
        () = std::future::ready(()) => {}
    }
    let start = Instant::now();
    assert_eq!(server.titles("signal a").await, ["a"]);
    let time = start.elapsed();
    assert!(time < TIME / 2, "{time:?}");
}

/// A check of one text can take long, so other work gets its turn after each one.
#[tokio::test]
async fn other_work_goes_on_during_the_check_of_an_answer() {
    let server = Server::new().await;
    let mut turns = 0;
    let other_work = async {
        loop {
            turns += 1;
            yield_now().await;
        }
    };
    let texts = tokio::select! {
        biased;
        answer = server.call("many-texts 1000") => answer.unwrap().len(),
        () = other_work => unreachable!(),
    };
    assert_eq!(texts, 1_000);
    // One less than the texts: after the last one, `biased` takes the answer before the other work.
    assert!(turns >= 999, "{turns} turns");
}

#[tokio::test]
async fn other_work_goes_on_during_a_load() {
    let (sandbox, program) = (Sandbox::new().unwrap(), test_plugin());
    let mut turns = 0;
    let other_work = async {
        loop {
            turns += 1;
            yield_now().await;
        }
    };
    let fault = tokio::select! {
        biased;
        plugin = sandbox.load(program) => plugin.err(),
        () = other_work => unreachable!(),
    };
    assert_eq!(fault, None);
    // A build that holds the thread leaves at most some turns between its steps.
    assert!(turns > 100, "{turns} turns");
}
