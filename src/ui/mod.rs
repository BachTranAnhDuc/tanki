//! Terminal rendering.
pub mod draw;

#[cfg(test)]
mod testsupport;

#[cfg(test)]
mod snapshot;

pub use draw::draw;
