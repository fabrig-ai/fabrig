//! Agent tools as bounded values (client/ctl/README.md, 4).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
extern crate alloc;

/// Generated client wire translations (skein/docs/design/data/codec/maps.md, 9).
#[rustfmt::skip]
mod generated {
    pub(crate) mod client_wire;
}

pub mod adopt;
mod change;
mod charter;
pub mod chat_files;
mod checkpoint;
mod copy;
mod demo;
mod documents;
mod finding;
mod follow;
mod forge;
mod forges;
mod goal;
use temper_client_tools_attention::{attention, decided, dial, inbox, status};
pub use temper_client_tools_jig::jig;
pub mod key;
pub mod landing;
pub mod limits;
mod making;
pub mod mcp;
mod milestone;
pub mod recovery;
mod role_grant;
pub mod root;
mod settings;
pub mod table;
#[cfg(test)]
mod tests;
mod tier;
mod way;

pub mod help;

pub mod push;
