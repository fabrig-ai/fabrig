//! Task process pages, committed records and the live frontier (jig/docs/design/client/domain/contract/output.md, 3–6).
use super::{Cursor, Text};
use alloc::boxed::Box;
use skein_lib::{List, Wall};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OutputFrom {
    Start,
    End,
    After(Cursor),
    Before(Cursor),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProcessPage {
    pub processes: List<OutputProcess>,
    pub after: Option<Cursor>,
    /// The process places remain, but the task's output log was dropped.
    pub gone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputPage {
    pub process: OutputProcess,
    /// Stream order, even when read backwards.
    pub records: List<OutputRecord>,
    pub before: Option<Cursor>,
    pub after: Cursor,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputProcess {
    pub attempt: u64,
    pub process: u32,
    pub label: Text,
    pub started: Wall,
    pub length: u64,
    pub gaps: u64,
    pub end: Option<OutputEnd>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputRecord {
    pub at: u64,
    pub part: OutputPart,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OutputPart {
    Begin(OutputBegin),
    Chunk(OutputChunk),
    Gap(OutputGap),
    End(OutputEnd),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputBegin {
    pub label: Text,
    pub started: Wall,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutputChunk {
    pub bytes: Box<[u8]>,
    pub runs: List<OutputRun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputRun {
    pub pipe: OutputPipe,
    pub length: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputPipe {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputGap {
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputEnd {
    pub ending: OutputEnding,
    pub ended: Wall,
    pub read: u64,
    pub dropped: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputEnding {
    Exited { code: u8 },
    Signalled { signal: u8 },
    Deadline,
    Cancelled,
}

/// The latest process and the length of its committed output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputFrontier {
    pub attempt: u64,
    pub process: u32,
    pub length: u64,
    pub ended: bool,
}
