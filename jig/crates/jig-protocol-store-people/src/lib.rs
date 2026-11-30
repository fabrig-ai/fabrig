//! The store's people record codecs (jig/docs/design/protocol/components.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current people family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/people-v17.schema");

#[rustfmt::skip]
#[path = "generated/people.rs"]
pub mod people_v17;
