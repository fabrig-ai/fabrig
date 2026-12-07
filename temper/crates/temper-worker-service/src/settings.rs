//! The worker settings (temper/docs/design/protocol/services.md, 5).
pub use crate::worker_settings::Agent;
use alloc::boxed::Box;
pub use temper_service_core::settings::{Adapter, Files, PROGRAM_PATH_BYTES, Program};
/// A worker's settings: jig's part and temper's (protocol/configuration/worker.md,
/// section 1); 09 builds the worker from it.
#[derive(Debug)]
pub struct Worker {
    pub jig: jig_protocol_config::Worker,
    /// The worker's root directory: workspaces, trash and home under it.
    pub root: Box<[u8]>,
    /// The absolute path of the git program, or none on this machine.
    pub git: Option<Box<[u8]>>,
    pub confinement: Confinement,
}

/// Device files every confined run may read and write (domain/worker/reach.md, 2).
pub const REACH_DEVICES: &[&[u8]] = &[b"/dev/null", b"/dev/zero", b"/dev/full", b"/dev/random", b"/dev/urandom"];

/// Which reach the worker asks for at each run's agent spawn (domain/worker/reach.md, 2).
#[derive(Clone, Debug)]
pub enum Confinement {
    /// `reach.unconfined = true`: spawn without a reach or private scratch.
    Unconfined,
    /// No confinement asked for; spawn without a reach or private scratch.
    Stock,
    /// Checked settings for runs with their own reach and scratch.
    Confined(Box<ReachSettings>),
}

/// The deployment's checked paths and environment bindings.
#[derive(Clone, Debug)]
pub struct ReachSettings {
    /// Absolute, resolved, present paths, deduplicated at startup.
    pub machine: Box<[Box<[u8]>]>,
    pub toolchains: Box<[Toolchain]>,
    pub caches: Box<[Cache]>,
    /// Absolute, resolved scratch parent; None names `scratch` under the worker's root.
    pub scratch: Option<Box<[u8]>>,
}

/// A read-only installation with variables that point tools to it.
#[derive(Clone, Debug)]
pub struct Toolchain {
    /// Absolute and resolved.
    pub path: Box<[u8]>,
    pub variables: Box<[Box<[u8]>]>,
    /// The configuration key, for diagnostics.
    pub key: Box<[u8]>,
}

/// A named cache, its sharing policy and variables that point tools to it.
#[derive(Clone, Debug)]
pub struct Cache {
    /// A unique, safe path component.
    pub name: Box<[u8]>,
    pub way: Way,
    pub variables: Box<[Box<[u8]>]>,
    /// The configuration key, for diagnostics.
    pub key: Box<[u8]>,
}

/// How runs share a cache; configured paths are absolute and resolved.
#[derive(Clone, Debug)]
pub enum Way {
    /// The host alone writes it.
    ReadOnly(Box<[u8]>),
    /// Each workstream has its own writable copy.
    Workstream,
    /// All runs may write it.
    Shared(Box<[u8]>),
}
