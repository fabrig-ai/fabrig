//! Lazy program conversations and source commands (protocol/programs.md, 3–4, and protocol/programs-claude-code.md, 1, and protocol/programs.md, 9).
//! `backend::Backend` owns startup files, MCP calls, program pipes and turns;
//! `Command` settles source commands, and `relay` bridges authenticated MCP IO.
//! Login contents and host policy stay outside this crate.
#![no_std]
#![forbid(unsafe_code)]
#![expect(
    clippy::manual_map,
    reason = "closures are out of step code (programming-model.md 10.3), so an Option is mapped by a match"
)]

extern crate alloc;

pub mod backend;
mod command;
pub mod mcp;
pub mod relay;
mod source;
mod status;
mod usage;

#[cfg(test)]
mod tests;

pub use backend::Given;
pub use command::{Command, Ended, Launch};
pub use source::{
    ANTHROPIC_DIRECTORY, ENVIRONMENT_BYTES, ENVIRONMENT_ENTRIES, Error, Programs, configuration_directory, environment,
    keeps,
};
pub use status::{
    EMAIL_BYTES, Method, SIGN_IN, SIGN_OUT, STATUS, STATUS_BYTES, SUBSCRIPTION, Status, USAGE, USAGE_BYTES, email,
    status,
};

pub use usage::usage_result;

/// The agent binary mode that execs a program to die with its agent (protocol/programs-claude-code.md, 1.1).
pub const PROGRAM_CHILD_FLAG: &str = "--program-child";

/// The program child failed before exec (protocol/programs-claude-code.md, 1.1).
pub const PROGRAM_CHILD_SETUP_FAILED: u8 = 125;

/// The program child's exec failed for a reason other than a missing program (protocol/programs-claude-code.md, 1.1).
pub const PROGRAM_CHILD_EXEC_FAILED: u8 = 126;

/// The program child's exec found no program (protocol/programs-claude-code.md, 1.1).
pub const PROGRAM_CHILD_MISSING: u8 = 127;
