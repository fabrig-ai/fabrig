//! The forge and repository tools (temper/docs/design/client/ctl/tools-crates.md, 2).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]

extern crate alloc;

pub mod adopt;
pub mod checkpoint;
mod demo;
pub mod forge;
pub mod forges;
pub mod key;
pub mod making;

use jig::table::Tool;
use temper_client_domain_forge::owner::Owner;
use temper_client_tools_jig::jig;

pub const DIAGNOSTIC_PREFIX: &[u8] = b"temper ctl";
pub const RUNNER: Owner = Owner::Runner;
#[derive(Debug)]
pub struct Limits {
    pub domain: temper_client_domain_forge::Limits,
    pub tools: jig::Limits,
}
impl Limits {
    #[must_use]
    pub fn new(domain: temper_client_domain_forge::Limits, tools: jig::Limits) -> Self {
        Self { domain, tools }
    }
}

/// The host's tool numbering and next-step style for this call.
#[derive(Debug)]
pub struct Context {
    pub tools: &'static [&'static Tool],
    pub mcp: bool,
}

pub const DIRECTORY_PREFIX: &[u8] = b"temper ctl DIR ";

#[cfg(test)]
mod tests;
