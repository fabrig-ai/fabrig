//! The engine's store port (`jig/docs/design/domain/engine/vocabulary.md`, 2.4 and 2.6).

use crate::{
    Key, OutputProcess, OutputRecord, Record, TranscriptRow, TurnRecord, documents::deployment::StoreCensus, reads,
    start::RestoreRange,
};
use alloc::boxed::Box;
use jig_domain_notes as notes;
use jig_domain_tasks as tasks;
use skein_lib::Token;

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Out {
    Load {
        load: Token,
        range: Range,
    },
    /// Switch the pending generation, if any, after earlier commits.
    Switch,
}

#[derive(Hash, Debug)]
pub enum In {
    Loaded {
        load: Token,
        result: Answer,
    },
    /// The store has opened; the start begins.
    Opened {
        pending: bool,
    },
    /// The generation switched, or none was pending.
    Switched,
    /// The store's fill, as each commit is answered.
    Fill {
        bytes: u64,
    },
    /// The store's census of its keyspaces.
    Census(Box<StoreCensus>),
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Range {
    Record(Key),
    Proposal {
        task: u64,
        proposal: u64,
    },
    Window {
        task: u64,
        from: (u64, u32),
    },
    Notes(notes::Range),
    Read(Box<reads::Range>),
    Output {
        read: OutputRead,
        rows: u32,
        bytes: u64,
    },
    /// A page of the start's ordered walk, at the store's place.
    Start {
        ranges: Box<[RestoreRange]>,
        after: Option<Cursor>,
    },
}

#[derive(Hash, Debug)]
pub enum Answer {
    Rows(Rows),
    Output(Box<OutputAnswer>),
    Cut { turn: TurnRecord, bytes: u64, more: bool },
    Failed(Failure),
}

/// A task's output log (jig/docs/design/protocol/store/output.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OutputRead {
    /// A task's processes, by attempt then process, past `after`.
    Processes { task: u64, after: Option<(u64, u32)> },
    /// One process's records, from its begin, end, or a cursor the component gave.
    Page { task: u64, attempt: u64, process: u32, backwards: bool, after: Option<u64> },
}

impl OutputRead {
    #[must_use]
    pub const fn task(self) -> u64 {
        match self {
            Self::Processes { task, .. } | Self::Page { task, .. } => task,
        }
    }
}

/// The terminal of an output read (jig/docs/design/protocol/store/output.md, 4).
#[derive(Hash, Debug)]
pub enum OutputAnswer {
    /// `gone`: the task's output log was dropped, its places kept.
    Processes {
        processes: Box<[OutputProcess]>,
        next: Option<(u64, u32)>,
        gone: bool,
    },
    Records {
        records: Box<[OutputRecord]>,
        next: Option<u64>,
        span: (u64, u64),
        process: OutputProcess,
    },
    /// The task has no output log: none was written, or it was dropped.
    Gone,
    /// The task has an output log, and no such process.
    Missing,
    /// The read could not give a whole, current record.
    Unread,
}

#[derive(Hash, Debug)]
pub enum Rows {
    Timeline(Box<reads::TimelineRows>),
    Records {
        records: Box<[Record]>,
        more: bool,
    },
    Turns {
        turns: Box<[TranscriptRow]>,
        more: bool,
    },
    Read {
        rows: Box<[reads::Row]>,
        next: Option<reads::Position>,
    },
    /// A page cut before its first key, with no preceding key for a cursor.
    ReadStart,
    /// The start's page in store order, with its next place if any.
    Start {
        items: Box<[Item]>,
        next: Option<Cursor>,
    },
}

#[derive(Hash, Debug)]
pub enum Failure {
    Busy,
    Gone,
    TooLinked { joins: u32 },
    TurnProblem { task: u64, attempt: u64, turn: u32, owner: Box<tasks::TaskRecord>, why: reads::TurnFailure },
    Unread,
    Failed,
}

/// One item in the start's store walk.
#[derive(Hash, Debug)]
pub enum Item {
    /// A decoded row to restore or sweep.
    Record(Record),
    /// A row whose owner the store could not load.
    Missing { record: Key, target: Key },
}

/// The store's place in a start walk, read by the store alone.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Cursor {
    pub interval: u32,
    pub after: Box<[u8]>,
}

/// A store write of the core or its start.
#[derive(Hash, Debug)]
pub enum Write {
    /// Append to a task’s output log (jig/docs/design/protocol/store/output.md, 3).
    Output { task: u64, record: OutputRecord },
    /// Drop a task transcript whole with its places (jig/docs/design/protocol/store/transcripts.md, 5, jig/docs/design/protocol/store/growth.md, 1.1;
    /// jig/docs/design/domain/people/acts.md, 2).
    DropTranscript { task: u64 },
    /// Drop a task history log whole (jig/docs/design/protocol/store/logs.md, 3 and 9).
    DropHistory { task: u64 },
    /// Copy the old held revision to history without materialising it in the core.
    CopySettingsRevision(u32),
    /// Save one authentic core or child record.
    Save(Record),
    /// Erase one authentic core or child key.
    Erase(Key),
    /// Commit the start's mark before wires are served.
    Wires,
}
