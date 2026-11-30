//! Temper's generated store records (temper/docs/design/protocol/store-versions.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current store schema text (skein/docs/design/data/codec/golden.md, 1).
#[expect(clippy::disallowed_macros, reason = "the codec embeds the current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/store-v25.schema");

#[rustfmt::skip]
#[path = "generated/store.rs"]
pub mod v25;
