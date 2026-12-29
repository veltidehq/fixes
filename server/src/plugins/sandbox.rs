//! Runs a Plugin: each call in a new sandbox, with fixed limits and nothing from outside.
// NOTE: only the names that the acceptance tests need. It accepts each program and reports nothing until Build writes it.
#![expect(dead_code, reason = "Build uses the fields that nothing reads yet")]

use std::fmt;
use std::time::Duration;

use uuid::Uuid;

use super::{Refusal, Signal, SignalFormat};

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

/// An event as the Source sent it, with the names of its headers in small letters.
pub struct Event {
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A Signal with what Fixes knows about it.
/// NOTE: without `Debug`, as `Signal`.
pub struct ReceivedSignal {
    pub connection: Uuid,
    pub source: String,
    pub kind: Kind,
    pub signal: Signal,
}

/// Why a Plugin gave no answer. It never has text or numbers of the event or of the answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    NoEngine { cause: String },
    TooLarge { size: usize, limit: usize },
    NotAPlugin { cause: String },
    TooMuchMemory { limit: usize },
    TooMuchTime { limit: Duration },
    Stopped { cause: String },
    TooManySignals { count: usize, limit: usize },
    Unreadable,
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for Fault {}

/// A program that fills the Plugin Interface, ready for calls.
pub struct Plugin;

pub struct Sandbox {
    _format: SignalFormat,
}

impl Sandbox {
    pub fn new() -> Result<Self, Fault> {
        let format = SignalFormat::new().map_err(|error| Fault::NoEngine {
            cause: error.to_string(),
        })?;
        Ok(Self { _format: format })
    }

    pub async fn load(&self, _program: Vec<u8>) -> Result<Plugin, Fault> {
        Ok(Plugin)
    }

    /// One result for each text of the Plugin, in its order.
    pub async fn read_event(
        &self,
        _plugin: &Plugin,
        _connection: &Connection,
        _event: &Event,
    ) -> Result<Vec<Result<ReceivedSignal, Refusal>>, Fault> {
        Ok(Vec::new())
    }
}
