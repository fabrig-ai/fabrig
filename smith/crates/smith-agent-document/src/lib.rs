//! The agent's document helpers keep no state and never know the agent's run.
//! `config` reads, resolves and checks the document; `trace` holds its settings.
//! `program` checks a program's directories and prepares its terminal sign-in.

#[cfg(unix)]
pub mod program;

pub mod config;
pub mod trace;

pub use config::kernel_operations;
pub use smith_agent_profile::host_limits;

#[cfg(test)]
mod fixture;
