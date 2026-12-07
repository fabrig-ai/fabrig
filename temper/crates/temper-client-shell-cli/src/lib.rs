//! One-shot command host over the tools' root (client/ctl/README.md, 4).
#![forbid(unsafe_code)]
pub mod arguments;
pub mod calls;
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
