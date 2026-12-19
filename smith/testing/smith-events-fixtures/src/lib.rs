//! Shared fixtures.
//! Tiny event codec entrances for deterministic tests (skein/docs/foundation/testing-strategy.md, section 1).
#![no_std]

extern crate alloc;

pub mod golden;
pub mod samples;

use smith_events::Limits;

/// Metadata, captured content and list limits for focused record tests.
pub const SMALL: Limits = Limits { string: 64, content: 1024, items: 4 };
