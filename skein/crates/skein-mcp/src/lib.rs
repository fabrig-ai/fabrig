//! MCP server messages, with no transport or policy (skein/docs/design/net/mcp.md, 1–3).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod batch;
mod json;
mod reply;
mod request;
mod server;
mod splitter;

#[cfg(test)]
mod tests;

use alloc::boxed::Box;

pub use server::Server;
pub use splitter::Splitter;

/// One framed input, without its LF (skein/docs/design/net/mcp.md, 2).
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Message(Box<[u8]>),
    Oversized,
}

/// The server's information and cache lifetime (skein/docs/design/net/mcp.md, 3.1).
#[derive(Debug)]
pub struct About {
    pub name: Box<[u8]>,
    pub version: Box<[u8]>,
    pub instructions: Option<Box<[u8]>>,
    pub ttl_ms: u32,
}

/// A tool as the server lists it (skein/docs/design/net/mcp.md, 3.1 and 6.3).
#[derive(Debug)]
pub struct Tool {
    pub name: Box<[u8]>,
    pub description: Box<[u8]>,
    pub input_schema: Box<[u8]>,
    pub read_only: Option<bool>,
    pub destructive: Option<bool>,
    pub idempotent: Option<bool>,
    pub open_world: Option<bool>,
}

/// The host's positive limits (skein/docs/design/net/mcp.md, 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub line_bytes: u32,
    pub answer_bytes: u32,
    pub depth: u32,
    pub name_bytes: u32,
    pub id_bytes: u32,
    pub calls: u32,
    pub batch: u32,
}

/// Why the server could not start (skein/docs/design/net/mcp.md, 3.1).
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Name { tool: Box<[u8]> },
    Schema { tool: Box<[u8]> },
    TooLarge,
}

/// A call's handle, never reused by the server (skein/docs/design/net/mcp.md, 3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallId(u64);

/// An event for the host, or a complete line with its LF (skein/docs/design/net/mcp.md, 3.2).
#[derive(Debug, PartialEq, Eq)]
pub enum Out {
    Write(Box<[u8]>),
    Call { call: CallId, tool: Box<[u8]>, arguments: Box<[u8]> },
    Cancel { call: CallId },
}

/// A tool's result: UTF-8 text and optionally a JSON value (skein/docs/design/net/mcp.md, 3.2).
#[derive(Debug)]
pub struct Answer {
    pub text: Box<[u8]>,
    pub error: bool,
    pub structured: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Revision {
    Modern,
    Nov2024,
    Mar2025,
    Jun2025,
    Nov2025,
}

impl Revision {
    const fn version(self) -> &'static [u8] {
        match self {
            Self::Modern => b"2026-07-28",
            Self::Nov2024 => b"2024-11-05",
            Self::Mar2025 => b"2025-03-26",
            Self::Jun2025 => b"2025-06-18",
            Self::Nov2025 => b"2025-11-25",
        }
    }

    fn negotiate(offered: &[u8]) -> Self {
        for revision in [Self::Nov2024, Self::Mar2025, Self::Jun2025] {
            if offered == revision.version() {
                return revision;
            }
        }
        Self::Nov2025
    }
}
