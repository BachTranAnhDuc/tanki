//! Terminal rendering.
pub mod draw;

mod chrome;
mod text;

#[cfg(test)]
mod testsupport;

#[cfg(test)]
mod snapshot;

pub use draw::draw;
