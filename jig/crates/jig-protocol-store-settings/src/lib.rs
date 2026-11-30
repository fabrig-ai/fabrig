//! The store's settings record codecs (jig/docs/design/protocol/components.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current settings family schema text.
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/settings-v3.schema");

#[rustfmt::skip]
#[path = "generated/settings.rs"]
pub mod settings_v3;
