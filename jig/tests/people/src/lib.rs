//! The people child domain, with a scripted root, authority and tasks.
//! The parent closes each decision, commits its records and task together,
//! withholds replies until durability, and cold-restores from durable rows.
//! Referee observations come from client replies and durable task creations.
pub use jig_people_kit::*;
mod world;
pub use world::{ENDINGS, LIMITS, SIGN_IN_WINDOW, Settings, Stats, World, identity};

pub mod fixtures;
