//! Application conformance from durable records and independent neighbours
//! (`domain/testing.md`, 5–6, and `domain/testing-fakes.md`, 1).
#![forbid(unsafe_code)]
pub mod harness;
pub mod legacy;
pub mod peers;
pub mod referee;
pub mod store_check;
pub mod trace;
pub use harness::{
    Application, Clock, Cut, Durable, Fixture, Harness, Input, Opaque, Outcome, Output, Played, Reading, Systems,
    cut_passed,
};
pub use peers::{Party, Peers, Worker};
pub mod scenarios;

pub mod core;
