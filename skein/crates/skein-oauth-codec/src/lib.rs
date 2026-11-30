//! OAuth record codec (skein/docs/design/data/codec/README.md, section 2).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current family schema text (skein/docs/design/data/codec/golden.md, 1).
#[expect(clippy::disallowed_macros, reason = "the codec crate embeds its current schema text once")]
pub const SCHEMA: &str = include_str!("../schema/oauth-v3.schema");

#[rustfmt::skip]
#[path = "generated/oauth.rs"]
pub mod v3;
