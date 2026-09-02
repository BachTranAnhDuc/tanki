//! Terminal rendering.
pub mod draw;

mod chrome;
mod done;
mod error;
mod picker;
mod text;

#[cfg(test)]
mod testsupport;

#[cfg(test)]
mod snapshot;

pub use draw::draw;
