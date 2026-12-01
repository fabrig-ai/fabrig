//! The client contract's records for both ends (protocol/client/wire.md, section 1, and protocol/client/versions.md, section 1).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;

/// The current family schema text (skein/docs/design/data/codec/golden.md, section 1).
#[expect(clippy::disallowed_macros, reason = "the owner embeds its current schema text once")]
pub const CLIENT_SCHEMA: &str = include_str!("../schema/client-v45.schema");

/// The current family schema text (skein/docs/design/data/codec/golden.md, section 1).
#[expect(clippy::disallowed_macros, reason = "the owner embeds its current schema text once")]
pub const PUBLIC_SCHEMA: &str = include_str!("../schema/public-v2.schema");

mod approval;
pub use approval::{ApprovalCode, CODE_ALPHABET, CODE_LETTERS, CODE_TYPED_BYTES};

#[rustfmt::skip]
#[path = "generated/client.rs"]
pub mod v44;
pub use v44::*;

#[rustfmt::skip]
#[path = "generated/public.rs"]
pub mod public_v1;
mod public;
pub use public::{PublicIndexBounds, public_bounds, public_limits};

/// The independently versioned public wire (client/domain/contract/README.md, section 10).
pub const PUBLIC_VERSION: u16 = public_v1::VERSION;
/// The public wire's family fingerprint.
pub use public_v1::LAYOUT as PUBLIC_LAYOUT;
/// The public projects answer kind.
pub const PUBLIC_PROJECTS: u16 = 1;
/// The public board answer kind.
pub const PUBLIC_BOARD: u16 = 2;
/// The public task card answer kind.
pub const PUBLIC_CARD: u16 = 3;

/// The client wire version this release reads and writes.
pub const VERSION: u32 = {
    let [high, low] = v44::VERSION.to_be_bytes();
    u32::from_be_bytes([0, 0, high, low])
};
/// The client wire's family fingerprint.
pub use v44::LAYOUT;

mod table_full;
#[cfg(test)]
mod tests;
