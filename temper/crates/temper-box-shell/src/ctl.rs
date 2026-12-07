//! The executable's one-shot tools entry point (client/ctl/command-line.md, 1.1).
pub use temper_client_shell_cli::start::run;
#[cfg(test)]
pub(crate) use temper_client_shell_cli::start::{Command, parse};
