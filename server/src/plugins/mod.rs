//! Plugins: each one runs in a sandbox, and what it gives to the server is checked here, at the boundary.

mod sandbox;
mod signal;

#[cfg(test)]
mod tests;

pub use sandbox::{Connection, Event, Fault, Kind, Plugin, ReceivedSignal, Sandbox};
pub use signal::{Refusal, Signal, SignalFormat};
