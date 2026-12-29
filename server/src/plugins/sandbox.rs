//! Runs a Plugin: each call in a new sandbox, with fixed limits and nothing from outside.

mod engine;
mod fault;
mod guest;
mod program;

use std::fmt::Display;
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::{spawn_blocking, yield_now};
use tracing::Instrument;
use tracing::subscriber::{NoSubscriber, with_default};
use uuid::Uuid;
use wasmtime::Engine;
use wasmtime::component::{Component, Linker};

use super::{Refusal, Signal, SignalFormat};
pub use fault::Fault;
// NOTE: it is generated and has `Debug`, so never write it to a log.
pub use guest::Event;
use guest::{Guest, SignalPluginPre};

/// The calls that run at one time. The pool of the engine has places for exactly these.
const CALLS: u32 = 4;
const MAX_SIGNALS: usize = 1_000;

/// Where an event comes from. The Source and the kind of each Signal come from here, never from the Plugin.
pub struct Connection {
    pub id: Uuid,
    pub source: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Issue,
    Error,
    Alert,
}

/// A Signal with what Fixes knows about it.
/// NOTE: without `Debug`, as `Signal`.
pub struct ReceivedSignal {
    pub connection: Uuid,
    pub source: String,
    pub kind: Kind,
    pub signal: Signal,
}

/// A program that fills the Plugin Interface, ready for calls.
pub struct Plugin(SignalPluginPre<Guest>);

/// Build it one time, because it reserves the memory of all calls.
pub struct Sandbox {
    engine: Engine,
    format: SignalFormat,
    linker: Linker<Guest>,
    places: Semaphore,
    /// One build at a time, so that the memory of builds does not add up.
    builds: Arc<Semaphore>,
}

impl Sandbox {
    pub fn new() -> Result<Self, Fault> {
        let engine = engine::start(CALLS)?;
        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker).map_err(no_engine)?;
        Ok(Self {
            engine,
            format: SignalFormat::new().map_err(no_engine)?,
            linker,
            places: Semaphore::new(CALLS as usize),
            builds: Arc::new(Semaphore::new(1)),
        })
    }

    /// NOTE: the build has no sure limit on memory or time, so a program needs an approval first (Story 9.1, item 224).
    pub async fn load(&self, program: Vec<u8>) -> Result<Plugin, Fault> {
        let engine = self.engine.clone();
        let turn = self.builds.clone().acquire_owned();
        let turn = turn.await.map_err(no_engine)?;
        let build = spawn_blocking(move || {
            // The build goes on when nobody waits for it any more, so it keeps its turn itself.
            let _turn = turn;
            program::check(&program)?;
            // The compiler writes more than 1 GB for one Plugin at the level TRACE.
            let component = with_default(NoSubscriber::default(), || {
                Component::from_binary(&engine, &program)
            });
            component.map_err(|error| Fault::no_plugin(&error))
        });
        // The only error is a panic of the compiler.
        let component = build
            .await
            .map_err(|_| Fault::no_plugin("the build failed"))??;
        let plugin = self.linker.instantiate_pre(&component);
        let plugin = plugin.and_then(SignalPluginPre::new);
        plugin.map(Plugin).map_err(|error| Fault::no_plugin(&error))
    }

    /// One result for each text of the Plugin, in its order.
    pub async fn read_event(
        &self,
        plugin: &Plugin,
        connection: &Connection,
        event: &Event,
    ) -> Result<Vec<Result<ReceivedSignal, Refusal>>, Fault> {
        // The level of the span is `ERROR`, so that each level that shows a warning also shows its connection.
        let span = tracing::error_span!("plugin", connection = %connection.id);
        let read = async {
            // It also covers the check, so that at most four answers are in memory.
            let _place = self.places.acquire().await.map_err(no_engine)?;
            let texts = self.call(plugin, event).await.inspect_err(|fault| {
                tracing::warn!(%fault, "a Plugin gave no answer");
            })?;
            Ok(self.check(texts, connection).await)
        };
        read.instrument(span).await
    }

    async fn call(&self, plugin: &Plugin, event: &Event) -> Result<Vec<String>, Fault> {
        let texts = guest::call(&self.engine, &plugin.0, event).await?;
        if texts.len() > MAX_SIGNALS {
            return Err(Fault::TooManySignals { limit: MAX_SIGNALS });
        }
        Ok(texts)
    }

    async fn check(
        &self,
        texts: Vec<String>,
        connection: &Connection,
    ) -> Vec<Result<ReceivedSignal, Refusal>> {
        let mut results = Vec::with_capacity(texts.len());
        for text in texts {
            let signal = self.format.read(text.as_bytes());
            results.push(signal.map(|signal| ReceivedSignal {
                connection: connection.id,
                source: connection.source.clone(),
                kind: connection.kind,
                signal,
            }));
            // The check of one text can take long, and other work must not wait for all of them.
            yield_now().await;
        }
        results
    }
}

fn no_engine(error: impl Display) -> Fault {
    Fault::NoEngine {
        cause: format!("{error:#}"),
    }
}
