//! Plugins: what a Plugin gives to the server is checked here, at the boundary.

mod signal;

#[cfg(test)]
mod tests;

pub use signal::{Refusal, Signal, SignalFormat};
