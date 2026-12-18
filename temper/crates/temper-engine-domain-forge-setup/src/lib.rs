//! The setup coordinator the routing hosts beside the root (temper/docs/design/protocol/forge/engine.md, 6).
//!
//! It decides what the engine's setup routing used to decide in place, over values a test can build: the
//! person's links to GitHub, which only GitHub uses, the installations GitHub reports, how a picker read ends, and
//! how each GitHub run is admitted, answered and ended. `setup::Setup` is the one entry for GitHub forges: events in,
//! requests out. It also picks, runs and ends the root's repository-making rows. The routing hosts it, reads the facts off the engine before each step, and does what it answers:
//! root events, `clients.*` answers and staging stay there.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod forgejo;
pub mod github;
pub mod installations;
pub mod links;
pub mod local;
pub mod making;
pub mod reading;
pub mod runs;
pub mod setup;
