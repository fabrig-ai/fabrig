//! Typed client records and their forms.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
pub mod build;
pub mod diff;
mod errors;
pub mod form;
pub mod limits;
pub mod outcome;
mod parts;
pub mod printer;
pub mod progress;
pub mod records;
pub mod startup;
/// The client protocol's major version.
pub const CLIENT_VERSION: u32 = 1;
#[cfg(test)]
mod tests;
