//! The agent, run, session and tools together on a scripted typed host
//! (smith/docs/design/domain/run.md, section 12; smith/docs/design/domain/host.md, sections 2 and 10;
//! skein/docs/foundation/testing-strategy.md, sections 2.2, 6 and 7).
//!
//! The world keeps time, seeds, a fake checkout, a provider face, boundary
//! observations and pending host replies. It never knows provider grammar or
//! transport bytes. Its step, fire and resume entrances drive the domain under
//! bounded output pressure. The parent-delivery entrance exposes root requests
//! and accepts one sealed terminal through the shared schedule and flight ledger
//! (smith/docs/design/domain/run-delivery.md, section 1.2; smith/docs/design/domain/host.md, section 9).
//! An opt-in host-call entrance accepts the caller's complete Start and yields
//! each pending relay to its parent before the parent returns a `HostReply`
//! (smith/docs/design/domain/run.md, section 5.2; smith/docs/design/domain/host.md, section 9).
//!
//! A fixture translator recognizes the scripted fixtures, not arbitrary provider
//! documents. The independent referee sees only boundary observations. Facts
//! are checked after settlement against those observations; they never drive
//! the host. Replay and memory use skein's shared kit, with no local allocator.

pub mod backend;

mod faults;

pub mod fixture;

pub mod host_referee;

mod limits;

pub mod memory;

pub mod messages_referee;

pub mod referee;

pub mod script;

pub mod translate;

/// Shared typed checkout translation used by the local-host world.
pub use smith_tools_world::translate as checkout_io;

pub mod orders;

mod world;

pub use limits::{BUDGET, LIMITS, TIGHT};

pub use script::{JOBS, Job};

pub use world::{
    AccountNotice, Boundary, CompletionObservation, CompletionTerminal, DeliverySubmission, HostReply, HostSchedule,
    ModelLookup, Settings, World, delivered, world,
};

/// Build the scripted fake provider used by agent and local-host worlds.
#[must_use]
pub fn scripted_provider(config: &skein_fake_llm_domain::Config, seed: u64) -> skein_fake_llm_domain::Domain {
    skein_fake_llm_domain::Domain::configured(config, seed, script::all(), smith_session_world::provider::menu())
        .expect("shared agent scripts fit fake provider limits")
}

pub use world::charter as scripted_charter;
