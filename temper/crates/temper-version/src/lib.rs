//! A binary's build identity.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::{format, string::String};

/// The workspace's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The build's commit and tracked-file dirty mark, `unknown` in a debug build.
pub const COMMIT: &str = env!("TEMPER_INTERNAL_COMMIT");

/// A binary's version line, `NAME VERSION (COMMIT)`, without a newline.
#[must_use]
pub fn line(name: &str) -> String {
    format!("{name} {VERSION} ({COMMIT})")
}
