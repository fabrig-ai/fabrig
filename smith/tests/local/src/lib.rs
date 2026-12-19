//! Local-host world: the real in-process agent, scripted person and durable
//! typed store, and Skein's fake provider.
//! Agent conversation scripts and their translation come from smith-agent-world.

pub mod git;
pub mod person;
pub mod referee;
mod world;

pub use world::{Cut, GitFault, Scenario, Store, StoreFault, World};
