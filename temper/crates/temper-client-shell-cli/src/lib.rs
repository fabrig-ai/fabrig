//! One-shot command host over the tools' root (client/ctl/README.md, 4).
#![forbid(unsafe_code)]
pub mod arguments;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the setup and bound call entry points use this directory in subsequent changes")
)]
pub(crate) mod bound;
pub mod box_session;
pub mod calls;
pub mod connect;
mod directory;
pub mod host;
pub mod limits;
mod mcp;
mod output;
mod pending;
mod recovery;
mod signing;
pub mod start;
#[cfg(test)]
mod tests;
mod transport;
mod waited;
