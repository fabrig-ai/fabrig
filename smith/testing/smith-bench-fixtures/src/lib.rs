//! Shared fixtures.
//! Replay requests, recorded JSON edits and synthetic event records for benchmark tests.
//! Fixtures retain explicit inputs and expose no running agent state.

pub mod events;

pub mod files;

pub mod json;

pub mod request;

/// Benchmark stories shared by replaying and real binaries.
pub mod common;

/// Parity inputs and row derivation shared by both binaries.
pub mod parity;
