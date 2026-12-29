//! Calls at the same time: four run, the others wait, and none holds up other work.
// NOTE: each test here has one worker thread, the default of `tokio::test`.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::task::yield_now;
use tokio::time::sleep;

use super::Server;
use super::programs::{Component, test_plugin};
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
    for _ in 0..20 {
        sleep(Duration::from_millis(10)).await;
    }
    let is_going_on = calls.iter().all(|call| !call.is_finished());
    assert!(is_going_on, "the timers waited for the calls");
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
