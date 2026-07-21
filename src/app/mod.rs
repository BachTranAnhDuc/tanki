//! Application state machine.
pub mod state;

#[cfg(test)]
mod fake;

pub use state::{App, PickerEntry, Screen, Side};
