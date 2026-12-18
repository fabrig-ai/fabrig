//! The deterministic mmdebstrap domain.
#![forbid(unsafe_code)]
extern crate alloc;
pub mod apt;
pub mod face;
pub mod process;
pub mod resolve;
#[cfg(test)]
mod tests;
