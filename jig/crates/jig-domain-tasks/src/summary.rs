//! Ended task summaries and their next retention stage (protocol/store/retention.md, 3–4).
use crate::{
    Active, Domain, Ending, Executor, ExecutorPart, Flags, Funder, Numbers, Party, Phase, Status, TaskPurpose,
    TaskRecord, TaskResult,
};
use alloc::boxed::Box;
use jig_domain_contract::parts::OrdinaryDelegates;
use skein_lib::{Wall, bytes::utf8_prefix, length::usize_of};

pub const SUMMARY_TEXT: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum RetentionStage {
    Turns,
    Record,
    Summary,
    Forgotten,
    Proposal,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RetentionRow {
    pub stage: RetentionStage,
    pub since: Wall,
    pub number: u64,
}
impl RetentionRow {
    #[must_use]
    pub const fn of(record: &TaskRecord) -> Self {
        // A hosted attempt may have kept output without a turn, including an
        // earlier attempt of this task (jig/docs/design/protocol/store/output.md, 5).
        let may_have_output = record.attempt != 0
            && match &record.part {
                ExecutorPart::Agent(_) | ExecutorPart::Job(_) => true,
                ExecutorPart::Procedure(_) | ExecutorPart::Person(_) => false,
            };
        Self {
            stage: if record.ever_turned() || may_have_output { RetentionStage::Turns } else { RetentionStage::Record },
            since: match record.ended_at {
                Some(at) => at,
                None => record.changed,
            },
            number: record.number,
        }
    }
    #[must_use]
    pub const fn key(self) -> crate::Key {
        crate::Key::Retention { stage: self.stage, since: self.since, number: self.number }
    }
}

/// The chip's terminal class, without any full result payload.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SummaryEnding {
    Done,
    Failed,
    Cancelled { by: Party, at: Wall },
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SummaryResultKind {
    Job,
    Approved,
    Report,
    Verdict { code: u32 },
    Change { connector: u16, kind: u16, resource: u64 },
    NoChange,
    Failed,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SummaryResult {
    pub kind: SummaryResultKind,
    pub words: Box<[u8]>,
    pub words_cut: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SummaryEndings {
    pub done: u32,
    pub failed: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TaskSummary {
    pub number: u64,
    pub root: u64,
    pub depth: u32,
    pub requester: Party,
    pub project: u32,
    pub label: u32,
    pub flags: Flags,
    pub tracked: Option<u32>,
    pub executor: Executor,
    pub first_line: Box<[u8]>,
    pub first_line_cut: bool,
    pub ending: SummaryEnding,
    pub reason: Box<[u8]>,
    pub reason_cut: bool,
    pub result: Option<SummaryResult>,
    pub created_at: Wall,
    pub changed: Wall,
    pub last_activity: Wall,
    pub ended_at: Wall,
    pub numbers: Numbers,
    pub deadline: Option<Wall>,
    pub funder: Funder,
    pub ended_delegates: SummaryEndings,
    pub purpose: TaskPurpose,
    pub ordinary_endings: Option<SummaryEndings>,
    pub attempt: u64,
    pub activity: u64,
    pub result_position: u64,
    pub last_reply: u64,
    pub name: Option<Box<[u8]>>,
    pub work: u64,
    pub recipe: Option<crate::RecipeName>,
    pub kept_recipes: Option<crate::WorkRecipes>,
}
impl TaskSummary {
    /// The requester's name, or the kept first line and whether it was cut.
    #[must_use]
    pub fn title(&self) -> (&[u8], bool) {
        match &self.name {
            Some(name) => (name, false),
            None => (&self.first_line, self.first_line_cut),
        }
    }

    /// Whether this task was generated to close its requester.
    #[must_use]
    pub const fn is_closer(&self) -> bool {
        self.purpose.is_closer()
    }

    /// Direct ordinary delegates, with the old all-delegate counts as fallback.
    #[must_use]
    pub fn ordinary_delegates(&self) -> OrdinaryDelegates {
        self.ordinary_endings.unwrap_or(self.ended_delegates).ordinary_delegates()
    }

    #[must_use]
    pub fn of(record: &TaskRecord) -> Self {
        let (first_line, first_line_cut) = text(crate::boundary::first_line(&record.spec.words));
        let (ending, reason, result) = match &record.phase {
            Phase::Ended(Ending::Done(result)) => (SummaryEnding::Done, &[][..], Some(result)),
            Phase::Ended(Ending::Failed { reason }) => (SummaryEnding::Failed, reason.as_ref(), None),
            Phase::Ended(Ending::Cancelled { by, at, reason, result }) => {
                (SummaryEnding::Cancelled { by: *by, at: *at }, reason.as_ref(), result.as_ref())
            }
            Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Closing(_) => {
                unreachable!("a summary is made only for an ended task")
            }
        };
        let (reason, reason_cut) = text(reason);
        let result = match result {
            Some(value) => Some(SummaryResult::of(value)),
            None => None,
        };
        Self {
            number: record.number,
            root: record.root,
            depth: record.depth,
            requester: record.requester,
            project: record.project,
            label: record.label,
            flags: record.flags,
            tracked: record.tracked,
            executor: record.executor(),
            first_line,
            first_line_cut,
            ending,
            reason,
            reason_cut,
            result,
            created_at: record.created_at,
            changed: record.changed,
            last_activity: record.last_activity,
            ended_at: RetentionRow::of(record).since,
            numbers: record.numbers,
            deadline: crate::domain::deadline(record, record.changed),
            funder: record.funder,
            ended_delegates: SummaryEndings {
                done: record.ended_delegates.done,
                failed: record.ended_delegates.failed,
            },
            purpose: record.purpose,
            ordinary_endings: record.ordinary_endings,
            attempt: record.attempt,
            activity: record.activity,
            result_position: record.result_position,
            last_reply: record.last_reply(),
            name: record.name.clone(),
            work: record.work,
            recipe: record.recipe.clone(),
            kept_recipes: record.kept_recipes.as_deref().cloned(),
        }
    }
}
impl SummaryEndings {
    fn ordinary_delegates(self) -> OrdinaryDelegates {
        OrdinaryDelegates { done: self.done, total: self.done.saturating_add(self.failed), ..OrdinaryDelegates::ZERO }
    }
}

impl TaskRecord {
    pub(crate) fn count_ordinary_ending(&mut self, status: Status, closer: bool) {
        let mut endings = self.ordinary_ended_delegates();
        match status {
            Status::Done if !closer => endings.done = endings.done.saturating_add(1),
            Status::Failed if !closer => endings.failed = endings.failed.saturating_add(1),
            Status::Done | Status::Failed => {}
            Status::Cancelled => return,
        }
        self.ordinary_endings = Some(endings);
    }
}

impl Domain {
    /// Direct ordinary delegates of a live or retained task, excluding cancelled ones.
    #[must_use]
    pub fn ordinary_delegates(&self, row: &TaskRecord) -> OrdinaryDelegates {
        let mut counts = row.ordinary_ended_delegates().ordinary_delegates();
        for &number in &row.delegates {
            let Some(child) = self.task(number) else { continue };
            if child.is_closer() {
                continue;
            }
            let count = match child.phase {
                Phase::Active(Active::Due | Active::Preparing | Active::Claimed { .. } | Active::Running { .. }) => {
                    &mut counts.running
                }
                Phase::Waiting
                | Phase::Held { .. }
                | Phase::Closing(_)
                | Phase::Active(Active::Idle | Active::BackingOff { .. }) => &mut counts.waiting,
                Phase::Ended(_) => continue,
            };
            *count = count.saturating_add(1);
            counts.total = counts.total.saturating_add(1);
        }
        counts
    }
}

impl SummaryResult {
    fn of(result: &TaskResult) -> Self {
        let (kind, words) = match result {
            TaskResult::Job { .. } => (SummaryResultKind::Job, &[][..]),
            TaskResult::Approved { words, .. } => (
                SummaryResultKind::Approved,
                match words {
                    Some(words) => words.as_ref(),
                    None => &[],
                },
            ),
            TaskResult::Report { words } => (SummaryResultKind::Report, words.as_ref()),
            TaskResult::Verdict { code, words, .. } => (SummaryResultKind::Verdict { code: *code }, words.as_ref()),
            TaskResult::Change { connector, kind, resource, title, .. } => (
                SummaryResultKind::Change { connector: *connector, kind: *kind, resource: *resource },
                title.words.as_ref(),
            ),
            TaskResult::NoChange { words } => (SummaryResultKind::NoChange, words.as_ref()),
            TaskResult::Failure { reason } => (SummaryResultKind::Failed, reason.as_ref()),
        };
        let (words, words_cut) = text(words);
        Self { kind, words, words_cut }
    }
}
fn text(words: &[u8]) -> (Box<[u8]>, bool) {
    let prefix = utf8_prefix(words, usize_of(SUMMARY_TEXT));
    (Box::from(prefix), prefix.len() < words.len())
}
