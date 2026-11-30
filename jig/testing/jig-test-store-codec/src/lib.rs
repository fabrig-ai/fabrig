//! The test store's record codecs (tools/crates/design.md, section 3.2).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current family schema text (skein/docs/design/data/codec/golden.md, 1).
#[expect(clippy::disallowed_macros, reason = "the codec embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/test-connector-v2.schema");

#[rustfmt::skip]
#[path = "generated/test_connector.rs"]
pub mod v2;
