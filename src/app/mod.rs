//! Application state machine.
pub mod deck_tree;
pub mod state;

#[cfg(test)]
pub(crate) mod fake;

pub use deck_tree::{parent_path, DeckNode, DeckRow, DeckTree};
pub use state::{App, Screen, Side, TypeAnswerState};
