//! The QA loop's two documents and their seeds (protocol/setup/playground.md).
//! Files and processes belong to the binary; these checks and plans do no io.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

pub mod backends;
pub mod check;
pub mod credential;
pub mod demo;
pub mod forge;
pub mod laid;
pub mod limits;
pub mod llm;
pub mod oauth;
mod read;
pub mod steps;
pub mod transcript;
pub mod turn;
pub mod whiteboard;
mod wire;
pub use read::Refusal;

/// The whole JSON input bound, checked before decoding or creating any output.
pub const DOCUMENT_BYTES: u32 = 1 << 20;
/// Joint script payload and arrays, including both cue groups and fallback.
pub const SCRIPT_BYTES: u32 = 1 << 19;
/// One answer's owned parts and bytes, before the provider encodes it.
pub const ANSWER_BYTES: u32 = 1 << 16;
/// General document list bound; cue groups have their own bound.
pub const ENTRIES: u32 = 16;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "tests/forge.rs"]
mod source_tests;

#[cfg(test)]
#[path = "tests/shared_laying.rs"]
mod shared_laying_tests;

#[cfg(test)]
#[path = "tests/laid.rs"]
mod laid_tests;
