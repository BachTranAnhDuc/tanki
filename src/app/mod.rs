//! Application state machine.
pub mod state;

#[cfg(test)]
pub(crate) mod fake;

pub use state::{App, PickerEntry, Screen, Side, TypeAnswerState};
