//! Calls at the same time: four run, the others wait, and none holds up other work.
// NOTE: each test here has one worker thread, the default of `tokio::test`.

use std::time::{Duration, Instant};

use tokio::task::yield_now;
use tokio::time::sleep;

use super::Server;
use crate::plugins::Fault;

const TIME: Duration = Duration::from_secs(5);

/// The last call waits for two rounds of four. So its wait is longer than its own time, and it does not count.
#[tokio::test]
async fn a_fifth_call_waits_and_its_wait_does_not_count() {
    let server = Server::new().await;
    let endless = || async { server.call("count").await.err() };
    let start = Instant::now();
    let last = async { (server.titles("signal a").await, start.elapsed()) };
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
async fn other_work_goes_on_during_a_call_without_end() {
    let server = Server::new().await;
    let other_work = async {
        for _ in 0..50 {
            sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        answer = server.call("count") => panic!("the call ended first: {:?}", answer.err()),
        () = other_work => {}
    }
    // The call that nobody waits for any more is gone.
    assert_eq!(server.titles("signal a").await, ["a"]);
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
    assert!(turns >= 999, "{turns} turns");
}
