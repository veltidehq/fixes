//! Why a Plugin gave no answer, in words that repeat nothing of the event or of the answer.

use std::fmt;
use std::time::Duration;

use wasmtime::Trap;
use wasmtime_wasi::I32Exit;

use super::guest::MemoryLimit;

/// The cause can have names from the program, and somebody reads it.
const MAX_CAUSE: usize = 500;

/// It never has text or numbers of the event or of a Signal.
#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    NoEngine { cause: String },
    TooLarge { size: usize, limit: usize },
    NotAPlugin { cause: String },
    TooMuchMemory { limit: usize },
    TooMuchTime { limit: Duration },
    Stopped { cause: String },
    TooManySignals { limit: usize },
    Unreadable,
}

impl Fault {
    pub fn no_plugin(cause: impl fmt::Display) -> Self {
        let cause = format!("{cause:#}").chars().take(MAX_CAUSE).collect();
        Self::NotAPlugin { cause }
    }
}

/// The error of a call.
impl From<wasmtime::Error> for Fault {
    /// NOTE: the text of any other error can have a number that the Plugin took from the event.
    fn from(error: wasmtime::Error) -> Self {
        if let Some(MemoryLimit(limit)) = error.downcast_ref() {
            return Self::TooMuchMemory { limit: *limit };
        }
        let cause = if let Some(trap) = error.downcast_ref::<Trap>() {
            trap.to_string()
        } else if error.is::<I32Exit>() {
            "it ended itself".to_owned()
        } else {
            "its answer or a call of WASI was wrong or too large".to_owned()
        };
        Self::Stopped { cause }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEngine { cause } => write!(formatter, "the sandbox did not start: {cause}"),
            Self::TooLarge { size, limit } => {
                write!(
                    formatter,
                    "the program has {size} bytes, but the limit is {limit}"
                )
            }
            Self::NotAPlugin { cause } => write!(formatter, "the program is no Plugin: {cause}"),
            Self::TooMuchMemory { limit } => {
                write!(formatter, "it needed more than {limit} bytes of memory")
            }
            Self::TooMuchTime { limit } => write!(formatter, "it needed more than {limit:?}"),
            Self::Stopped { cause } => write!(formatter, "it stopped: {cause}"),
            Self::TooManySignals { limit } => {
                write!(formatter, "it gave more than {limit} Signals")
            }
            Self::Unreadable => formatter.write_str("it cannot read the event"),
        }
    }
}

impl std::error::Error for Fault {}
