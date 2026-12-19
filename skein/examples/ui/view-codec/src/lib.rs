//! The notes example's record codecs.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current notes schema text.
#[expect(clippy::disallowed_macros, reason = "the codec exports its own schema text to its consumers")]
pub const SCHEMA: &str = include_str!("../schema/notes-v1.schema");

#[rustfmt::skip]
#[path = "generated/notes.rs"]
pub mod records;
