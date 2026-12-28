//! Serves a port. `axum::serve` has no time limit for the header of a request, so this takes its place.

use std::pin::pin;
use std::time::Duration;

use axum::Router;
use axum::serve::Listener;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;

/// It also ends a connection without a request. So it is longer than the 60 s for which many proxies keep one.
const HEADER_LIMIT: Duration = Duration::from_secs(75);

/// Answers requests until `stop` ends, and then ends the answers on their way.
pub async fn serve(mut listener: TcpListener, router: Router, stop: impl Future<Output = ()>) {
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_LIMIT);
    let connections = GracefulShutdown::new();
    let mut stop = pin!(stop);
    loop {
        // This `accept` waits and goes on after an error, for example without a free file descriptor.
        let (stream, _) = tokio::select! {
            accepted = Listener::accept(&mut listener) => accepted,
            () = &mut stop => break,
        };
        let service = TowerToHyperService::new(router.clone());
        let connection = http.serve_connection(TokioIo::new(stream), service);
        let connection = connections.watch(connection);
        tokio::spawn(async move {
            // The client went away or was too slow, which is no problem of Fixes.
            if let Err(error) = connection.await {
                tracing::debug!(cause = %error, "a connection ended early");
            }
        });
    }
    drop(listener);
    connections.shutdown().await;
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::sync::Arc;

    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio::sync::{Notify, oneshot};
    use tokio::time::Instant;

    use super::*;

    const REQUEST: &[u8] = b"GET / HTTP/1.1\r\nHost: fixes\r\n\r\n";

    async fn read_answer(client: &mut TcpStream) -> String {
        let mut answer = [0; 1024];
        let length = client.read(&mut answer).await.unwrap();
        String::from_utf8_lossy(&answer[..length]).into_owned()
    }

    /// The clock of this test jumps to the next limit when nothing else can go on.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_does_not_end_its_header_loses_the_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new().route("/", get(async || "Fixes"));
        tokio::spawn(serve(listener, router, pending()));
        let mut client = TcpStream::connect(address).await.unwrap();
        // A whole request first, so that the server knows this connection before the clock jumps.
        client.write_all(REQUEST).await.unwrap();
        assert!(read_answer(&mut client).await.ends_with("Fixes"));

        let begin = Instant::now();
        client.write_all(&REQUEST[..20]).await.unwrap();
        let mut rest = Vec::new();
        let ended =
            tokio::time::timeout(Duration::from_secs(76), client.read_to_end(&mut rest)).await;
        assert!(ended.is_ok(), "the connection is still open");
        // The README names 75 s for the proxy.
        assert!(begin.elapsed() >= Duration::from_secs(74));
    }

    #[tokio::test]
    async fn a_stop_waits_for_the_answer_on_its_way_and_takes_no_new_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (asked, finish) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let (has_asked, may_finish) = (asked.clone(), finish.clone());
        let slow = async move || {
            has_asked.notify_one();
            may_finish.notified().await;
            "the whole answer"
        };
        let (begin_stop, stop_begins) = oneshot::channel::<()>();
        let stop = async { stop_begins.await.unwrap_or_default() };
        let router = Router::new().route("/", get(slow));
        let server = tokio::spawn(serve(listener, router, stop));
        let mut client = TcpStream::connect(address).await.unwrap();
        client.write_all(REQUEST).await.unwrap();
        asked.notified().await;

        drop(begin_stop);
        while TcpStream::connect(address).await.is_ok() {
            tokio::task::yield_now().await;
        }
        assert!(!server.is_finished(), "the stop does not wait");
        finish.notify_one();
        assert!(read_answer(&mut client).await.ends_with("the whole answer"));
        server.await.unwrap();
    }
}
