//! The two limits of time: 10 s for one request, and 30 s for the whole test. The clock jumps to the next limit.

use std::time::Duration;

use tokio::time::Instant;

use super::*;

#[tokio::test(start_paused = true)]
async fn one_request_ends_after_10_s() {
    let key = private_key();
    let github = GitHub::start(|_| Reply::Silence).await;
    for address in [&github.address, &half_an_answer(false).await] {
        let begin = Instant::now();
        let test = test_at(address, &key).await;
        assert_eq!(test, failed(Reason::NoAnswerInTime, None));
        let waited = begin.elapsed();
        assert!(waited >= Duration::from_secs(10), "{waited:?}");
        assert!(waited < Duration::from_secs(11), "{waited:?}");
    }
    assert_eq!(github.received().len(), 1);
}

/// Each answer is in time, and there is always one more page.
#[tokio::test(start_paused = true)]
async fn the_whole_test_ends_after_30_s() {
    let key = private_key();
    let github = GitHub::start(|request| {
        let body = if request.operation.ends_with("/installations") {
            let one = |id: usize| {
                json!({
                    "id": id, "account": {"login": "x"}, "permissions": rights(),
                    "suspended_at": "2026-12-01T08:00:00Z",
                })
            };
            (0..100).map(one).collect()
        } else {
            json!({
                "id": 1, "name": "x", "html_url": "x", "owner": {"login": "x"},
                "permissions": rights(),
            })
        };
        Reply::After(Duration::from_secs(9), Reply::Json(200, body).into())
    })
    .await;
    let begin = Instant::now();
    let test = test_at(&github.address, &key).await;
    // Only the reason: a part of the accounts would look like all of them.
    assert_eq!(test, failed(Reason::NoAnswerInTime, None));
    let waited = begin.elapsed();
    assert!(waited >= Duration::from_secs(30), "{waited:?}");
    assert!(waited < Duration::from_secs(31), "{waited:?}");
    assert_eq!(github.received().len(), 4);
}
