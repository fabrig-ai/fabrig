//! Note write and refusal values (jig/docs/design/domain/engine/briefs.md, 2).

use alloc::boxed::Box;
use skein_lib::List;

/// A connector's bounded resource pattern, preserving literal segment boundaries.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Pattern {
    pub segments: Box<[Box<[u8]>]>,
    pub last: Last,
}

/// The terminal matching rule of a resource pattern.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Last {
    Exact(Box<[u8]>),
    Open(Box<[u8]>),
}

/// Where a note applies.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Scope {
    /// The whole deployment.
    Deployment,
    /// One project.
    Project { project: u32 },
    /// One goal in a project.
    Goal { project: u32, goal: u64 },
    /// Resources matching a connector's pattern in a project.
    Resources { project: u32, connector: u16, pattern: Pattern },
    /// A person's own preferences, in no project (jig/docs/design/domain/engine/briefs.md, 2.1).
    Party { party: u64 },
}

/// Who last wrote an entry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Author {
    /// A party corrected or made the entry.
    Party { party: u64 },
    /// A task's attempt wrote it.
    Task { task: u64, attempt: u64 },
}

/// The fields supplied for a new entry or correction.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct New {
    pub name: u64,
    pub scope: Scope,
    pub description: Box<[u8]>,
    pub body: Box<[u8]>,
    pub references: List<u64>,
    pub author: Author,
}

/// Why a write was refused without changing the store.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    /// Another call is being served.
    Busy,
    /// A field exceeds its configured bound.
    Oversized,
    /// No more entries fit in this scope.
    Full,
    /// A new entry already has this name.
    Exists,
    /// The named entry is absent.
    Missing,
    /// The entry is newer than the revision the writer saw.
    Moved { revision: u32 },
    /// The entry's revision has reached its numeric bound.
    RevisionExhausted,
    /// The range starts before line 1 or runs past the body's end.
    PastEnd { lines: u32 },
    /// A body or a party's preference line would pass its bound; `bytes` saturates at `u32::MAX`.
    PastBound { bytes: u32, bound: u32 },
    /// A headline is missing, invalid, or named where it does not belong.
    Headline,
}

/// The lines a range write replaces (jig/docs/design/domain/engine/briefs.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LineRange {
    /// The 1-based first line replaced; with `remove` 0, any line past the last appends.
    pub first: u32,
    /// Lines replaced from `first`; 0 to insert.
    pub remove: u32,
    /// Continue the preceding line without a newline before the replacement.
    pub join: bool,
}
