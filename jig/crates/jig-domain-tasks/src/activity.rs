//! Immutable task activity in commit order (domain/engine/decisions.md, sections 1.4 and 1.5, and domain/engine/executors-transcripts.md, section 1).
//! Only the last position is live. Messages retain their original admission,
//! before unread hints merge; history and lifecycle rows are named for demand loads.
use crate::{MessageFamily, MessageKind, Party, Request, Stored, TaskRecord, Word};
use alloc::boxed::Box;
use skein_lib::{Queue, Wall, length::len_u64};

/// One immutable line; its position never depends on wall-clock order.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ActivityLine {
    pub task: u64,
    pub position: u64,
    pub at: Wall,
    pub line: Line,
}

/// Ordered semantic activity; larger retained records are loaded by their exact identity.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Line {
    TalkOpened {
        party: u64,
    },
    TalkEnded {
        party: u64,
        lapsed: bool,
    },
    Words {
        message: u64,
        by: Party,
        kind: MessageKind,
        words: Box<[u8]>,
    },
    Heard(Word),
    /// A notice sent by this task, kept after its recipient's waiting entry clears.
    Notified {
        recipient: Party,
        word: Word,
    },
    RunBegan {
        attempt: u64,
        why: Why,
        resumed: bool,
        fresh: Option<Fresh>,
    },
    RunEnded {
        attempt: u64,
        end: EndKind,
        spent: u64,
        bound: Option<crate::RunBound>,
        cut: crate::CutDescriptions,
    },
    Turn {
        reply: u64,
        attempt: u64,
        turn: u32,
        read: Option<u64>,
    },
    Decided {
        revision: u64,
        proposal: Option<DecidedProposal>,
        llm: Option<Box<DecidedLlm>>,
    },
    Milestone {
        position: u64,
    },
    NowWritten {
        attempt: u64,
        line: Box<[u8]>,
    },
    Stood {
        attempt: u64,
        words: Box<[u8]>,
    },
    SessionEnded {
        attempt: u64,
        end: crate::SessionEnd,
    },
    /// The run finished done while its task was kept, and parked: the
    /// dependencies it waits for, at most `Limits.dependencies`
    /// (domain/tasks/lifecycle-endings.md, 1; domain/engine/executors.md).
    Kept {
        attempt: u64,
        pending: Box<[u64]>,
        question: Option<u64>,
    },
}

/// Why a resumable charter began fresh with an earlier window (domain/engine/executors-transcripts.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fresh {
    Moved,
    Closed,
    Cut,
    Limit,
    Session,
}

/// Maximum bytes retained from a standing run's result (jig/docs/design/domain/tasks/standing.md, 7).
pub const STOOD_WORDS: u32 = 512;

/// Maximum bytes retained from a Now's first line (jig/docs/design/domain/tasks/standing.md, 7).
pub const NOW_LINE: u32 = 512;

/// Maximum Unicode scalar values in a run’s Now headline (standing.md, 6).
pub const NOW_HEADLINE: u32 = 80;

/// Which proposal a decision line names, and whether it records its making.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecidedProposal {
    pub number: u64,
    pub made: bool,
}

/// An amendment's choice named at the decision, independent of later catalogue edits.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecidedLlm {
    pub account: Option<u32>,
    pub main: Option<DecidedModel>,
    pub subagents: Option<Box<[DecidedModel]>>,
    pub later: Option<DecidedLlmLater>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecidedLlmLater {
    pub main: Option<DecidedModel>,
    pub subagents: Option<Box<[DecidedModel]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DecidedModel {
    pub model: Box<[u8]>,
    pub effort: Option<skein_lib::Name<32>>,
    pub speed: Option<skein_lib::Name<32>>,
}

pub use jig_domain_contract::ops::DueReason as Why;

/// The accepted terminal outcome; result bytes remain in their existing rows.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum EndKind {
    Parked,
    Finished,
    Cancelled,
    Failed {
        /// Failure class used by the retry policy.
        class: crate::Class,
        /// Contract failure kind retained for this attempt, independent of later runs.
        invalid_result: Option<crate::InvalidResult>,
        /// Why the result could not be read, if invalid without a contract kind.
        unreadable: Option<Box<[u8]>>,
    },
    Refused,
    Suspended {
        worker: u32,
        why: crate::SuspendWhy,
    },
}

pub(crate) fn append(task: &mut TaskRecord, at: Wall, line: Line, out: &mut Queue<Request>) {
    task.activity = task.activity.checked_add(1).expect("task activity position fits");
    out.push(Request::Save {
        record: Stored::Activity(ActivityLine { task: task.number, position: task.activity, at, line }),
    });
}

pub(crate) fn now_written(
    domain: &mut crate::Domain,
    env: &skein_lib::Env<crate::Limits>,
    number: u64,
    attempt: u64,
    line: &[u8],
    out: &mut Queue<Request>,
) {
    let Some(task) = crate::domain::task_mut(domain, number) else { return };
    if task.record.flags.ended_by != crate::EndedBy::Standing
        || crate::run::run_attempt(&task.record.phase) != Some(attempt)
    {
        return;
    }
    let line = Box::from(skein_lib::bytes::utf8_prefix(line, skein_lib::length::usize_of(NOW_LINE)));
    append(&mut task.record, env.wall, Line::NowWritten { attempt, line }, out);
    crate::domain::publish(domain, env, number, out);
}

pub(crate) fn message(task: &mut TaskRecord, word: &Word, bound: u32, out: &mut Queue<Request>) {
    let line = match crate::message_family(&word.kind) {
        MessageFamily::Spoken(_) => {
            Line::Words { message: word.number, by: word.from, kind: word.kind.clone(), words: word.words.clone() }
        }
        MessageFamily::Hint(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => Line::Heard(word.clone()),
    };
    append(task, word.at, line, out);
    crate::positions::message(task, word, bound);
}

/// Maximum complete bytes in an emitted line; referenced history/turn rows have their own bounds.
#[must_use]
pub fn line_bytes_limit(limits: &crate::Limits) -> Option<u64> {
    let caller = u64::from(crate::VERDICT_FIELDS.min(limits.result_bytes))
        .checked_mul(u64::try_from(size_of::<crate::ResultField>()).ok()?)?
        .checked_add(u64::from(limits.message_bytes.max(limits.result_bytes)))?
        .checked_add(u64::from(limits.result_bytes))?;
    let notice = len_u64(crate::ANSWER_NOTICE_BYTES);
    let cut = u64::from(crate::RunStop::COMMANDS)
        .checked_mul(len_u64(size_of::<Box<[u8]>>()).checked_add(u64::from(crate::RunStop::DESCRIPTION_BYTES))?)?;
    let named_choice = len_u64(size_of::<DecidedLlm>())
        .checked_add(u64::from(crate::SAVED_EFFORTS).checked_mul(u64::from(crate::MODEL_NAME_BYTES))?)?
        .checked_add(u64::from(crate::MODELS).checked_mul(2)?.checked_mul(len_u64(size_of::<DecidedModel>()))?)?;
    u64::try_from(size_of::<ActivityLine>())
        .ok()?
        .checked_add(caller.max(notice).max(cut).max(u64::from(STOOD_WORDS)).max(u64::from(NOW_LINE)).max(named_choice))
}

/// Whole-decision line ceiling: admission, decisions and lifecycle cascades,
/// plus one notice for each bounded standing interest.
#[must_use]
pub fn lines_per_decision(limits: &crate::Limits) -> Option<u32> {
    // Restored interests can exceed admission room, but each still takes an inbox slot.
    limits.tasks.checked_mul(12_u32.checked_add(limits.inbox_messages)?)
}
