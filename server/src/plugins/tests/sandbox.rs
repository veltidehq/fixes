//! Proves what a Plugin can give, what stops it, and that it reaches nothing outside its sandbox.

mod builds;
mod faults;
mod load;
mod log;
mod outside;
mod programs;
mod signals;
mod together;

use uuid::Uuid;

use crate::plugins::{Connection, Event, Fault, Kind, Plugin, ReceivedSignal, Refusal, Sandbox};

const MIB: usize = 1_048_576;

type Answer = Result<Vec<Result<ReceivedSignal, Refusal>>, Fault>;

/// The server with one Plugin that is loaded.
struct Server {
    sandbox: Sandbox,
    plugin: Plugin,
}

impl Server {
    /// With the test Plugin. The first word of a body is its command (`plugin-kit/test-plugin/`).
    async fn new() -> Self {
        Self::with(programs::test_plugin()).await
    }

    async fn with(program: Vec<u8>) -> Self {
        let sandbox = Sandbox::new().unwrap();
        let plugin = sandbox.load(program).await.unwrap();
        Self { sandbox, plugin }
    }

    async fn call(&self, body: impl AsRef<[u8]>) -> Answer {
        self.call_for(&connection("github", Kind::Issue), body)
            .await
    }

    async fn call_for(&self, connection: &Connection, body: impl AsRef<[u8]>) -> Answer {
        let event = event(&[("x-id", "42")], body);
        self.sandbox
            .read_event(&self.plugin, connection, &event)
            .await
    }

    /// The titles of the Signals that the Plugin gives for this body. Each text must be a Signal.
    async fn titles(&self, body: impl AsRef<[u8]>) -> Vec<String> {
        let answer = self.call(body).await.unwrap();
        answer
            .into_iter()
            .map(|one| title(&one.ok().unwrap()))
            .collect()
    }
}

fn connection(source: &str, kind: Kind) -> Connection {
    Connection {
        id: Uuid::now_v7(),
        source: source.to_owned(),
        kind,
    }
}

fn event(headers: &[(&str, &str)], body: impl AsRef<[u8]>) -> Event {
    let headers = headers.iter();
    Event {
        headers: headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_ref().to_vec(),
    }
}

fn title(received: &ReceivedSignal) -> String {
    let title = received.signal.content()["title"].as_str();
    title.unwrap().to_owned()
}
