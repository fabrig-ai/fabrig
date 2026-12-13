//! The agent shell keeps its service, startup configuration, inherited roots,
//! trace and error writer. It never knows the driving kernel or neighbours.
//! `Agent` hosts the service and `run` supplies its kernel and clock.
//! The hosted face takes all resources from its caller; native startup is Unix-only.
//! Contract: smith/docs/design/shell/README.md, sections 2.2 and 2.5; smith/docs/design/protocol/agent.md, sections 4–6.

extern crate alloc;

#[rustfmt::skip]
mod generated {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "generated to-domain functions uniformly take ownership (skein/docs/design/data/codec/maps.md, 4.1)"
    )]
    pub mod channel {
        include!("generated/channel.rs");
    }
}

mod agent_shell;

pub use smith_agent_document::{config, trace};
#[cfg(unix)]
pub mod dump;
pub mod list;
#[cfg(unix)]
pub use smith_agent_document::program;
#[cfg(unix)]
pub mod program_child;
#[cfg(unix)]
pub mod relay;

pub use agent_shell::{Agent, ProgramResources, Resources, given_up_line, identity};

#[cfg(unix)]
pub use agent_shell::{StartupError, command_exit, run, run_decoded, run_dumping};

pub use smith_protocol_program::PROGRAM_CHILD_FLAG;

#[cfg(test)]
mod tests;
