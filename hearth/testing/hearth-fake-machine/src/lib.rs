//! The machine's generic Linux half.
#![forbid(unsafe_code)]
extern crate alloc;
pub mod behind;
pub mod hearth;
pub mod linux;
pub use hearth::Machine;
#[cfg(test)]
mod tests;
