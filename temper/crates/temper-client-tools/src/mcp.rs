//! The ctl tools served over MCP, without the message or stdio layer
//! (temper/docs/design/client/ctl/mcp.md, sections 3, 4, 6 and 9).
use alloc::boxed::Box;
use skein_lib::bytes::concat;

mod admission;
mod help;
mod route;
mod tools;
pub use admission::{Admission, Class, Place, Refused};
pub use help::help_answer;
pub use route::{Asking, Help, Route, check_reach, route};
pub use tools::{INSTRUCTIONS, Tool, tools};

pub use crate::limits::MCP_ANSWER_BYTES as ANSWER_BYTES;

/// One text block and, for a successful JSON call in a supporting revision,
/// the stdout record as encoded JSON.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub text: Box<[u8]>,
    pub structured: Option<Box<[u8]>>,
    pub is_error: bool,
}
impl Answer {
    /// A refusal with one text block and no structured content.
    #[must_use]
    pub fn refused(line: Box<[u8]>) -> Self {
        Self { text: line, structured: None, is_error: true }
    }
}

/// Project a finished ctl call into a tool answer. A cancelled call has no
/// value to pass here. In JSON, only stdout is the record; stderr is text alongside it.
#[must_use]
pub fn answer(status: u8, stdout: Box<[u8]>, stderr: Box<[u8]>, json: bool, structured: bool) -> Answer {
    let (text, record) = if json && structured && (status == 0 || status == 3) && !stdout.is_empty() {
        (concat(&[&stderr, &stdout]), Some(stdout))
    } else if stderr.is_empty() {
        (stdout, None)
    } else if stdout.is_empty() {
        (stderr, None)
    } else {
        (concat(&[&stderr, &stdout]), None)
    };
    Answer { text, structured: record, is_error: status == 1 || status == 2 }
}
