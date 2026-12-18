//! A fake setup host: `skein-forge-setup`'s host protocol without HTTP, playing GitHub's plans in
//! memory over the fake forge's Apps (skein/docs/design/forge/setup/github.md, 1).
//!
//! The real plan machines run as they are. Each send they make is answered from the domain's Apps
//! and installations; each item read and write goes up as a need for the owner, as the real host
//! does. Nothing is sent and no timer runs.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
extern crate alloc;
mod copying;
mod creation;
mod host;
mod key;
mod replies;
mod repositories;
mod run;
mod states;
pub use host::FakeHost;

#[cfg(test)]
mod tests;
