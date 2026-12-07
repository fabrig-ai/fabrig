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

mod change;
mod charter;
pub mod chat_files;
mod copy;
mod documents;
mod finding;
mod follow;
mod goal;
use temper_client_tools_attention::{attention, decided, dial, inbox, status};
pub use temper_client_tools_forge::{adopt, key};
use temper_client_tools_forge::{checkpoint, forge, forges, making};
pub use temper_client_tools_jig::jig;
pub mod landing;
pub mod limits;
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
