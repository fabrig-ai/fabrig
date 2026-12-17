//! The setup coordinator the routing hosts beside the root (temper/docs/design/protocol/forge/engine.md, 6).
//!
//! It decides what the engine's setup routing used to decide in place, over values a test can build: for now the
//! person's links to GitHub, which only GitHub uses, the installations GitHub reports, and how a picker read ends.
//! The routing hosts it, feeds it the time and which forges are busy, and does what it answers: root events, `clients.*` answers and staging stay there.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod github;
pub mod installations;
pub mod links;
pub mod reading;
pub mod runs;
