//! The component's simulated crashing disk world.
#![forbid(unsafe_code)]
pub mod frame_reads;
pub mod model;
pub mod referee;
pub mod root;
pub mod upgrade_fixtures;
pub mod world;
pub use world::{Restored, World};
