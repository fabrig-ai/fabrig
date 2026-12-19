//! Reusable local host, terminal, browser, peer configuration and outside
//! referee. Processes keep only their IO
//! and public observations; Skein owns the loop, hosting, replay and heaps.

pub mod oauth;

pub mod terminal;

pub mod llm;

pub mod git;

pub mod referee;

pub mod process;

pub mod world;
pub use world::{Authentication, Files, Lending, Placement, World};

pub mod credential_fixture;

pub mod fixture;
