//! Public task facts at their deciding step (jig/docs/design/domain/tasks/history.md, 1, 3).
use crate::{Domain, Ending, Hold, New, Party, Request, Stored, TaskRecord, domain};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Wall};

mod needs;
pub use needs::{Exposure, NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, PersonForm};
pub(crate) use needs::{answered, prune};

pub const TITLE_BYTES: usize = 256;
pub const SNIPPET_BYTES: usize = 256;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelineTask {
    pub task: u64,
    pub title: Box<[u8]>,
}

/// The conversation and the person from whose standing the admission acted.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelineSource {
    pub task: TimelineTask,
    pub person: u64,
    pub project: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TimelineEnding {
    Done,
    Failed,
    Cancelled { by: Party },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TimelineKind {
    Made { actor: Option<Party>, requester: Option<Party>, source: Option<TimelineSource> },
    Delegated { first: bool, members: Box<[TimelineTask]> },
    FirstStart,
    Ended { ending: TimelineEnding },
    Words { sender: u64, snippet: Option<Box<[u8]>> },
    Amended { actor: Party },
    Held { actor: Option<Party>, why: Hold },
    Released { actor: Party },
    NeedAsked { need: NeedIdentity, question: NeedQuestion, scope: NeedScope },
    NeedAnswered { need: NeedIdentity, actor: Party, choice: Option<Box<[u8]>>, scope: NeedScope },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelineEvent {
    pub number: u64,
    pub at: Wall,
    pub task: TimelineTask,
    pub kind: TimelineKind,
}

/// One payload, addressed by its source task and event number. `also` supplies
/// additional stream addresses, never its own. Needs can address their exposure ancestry here.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelineFact {
    pub event: TimelineEvent,
    pub also: Box<[u64]>,
}

/// The store's wall-keyed locator; its commit bounds first-page membership.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimelineIndex {
    pub address: u64,
    pub at: Wall,
    pub source: u64,
    pub number: u64,
    pub commit: u64,
}

/// The latest invalidation of this stream, and whether its own history is hidden.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimelineSeal {
    pub task: u64,
    pub epoch: u64,
    pub hidden: bool,
}

/// Live progress, saved with the fact. Unknown flags are for pre-timeline live rows.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TimelineProgress {
    pub last: u64,
    pub started: Option<bool>,
    pub delegated: Option<bool>,
    pub open: Box<[Exposure]>,
}
impl TimelineProgress {
    pub(crate) fn new() -> Self {
        Self { last: 0, started: Some(false), delegated: Some(false), open: Box::new([]) }
    }

    fn earlier() -> Self {
        Self { last: 0, started: None, delegated: None, open: Box::new([]) }
    }
}

impl TimelineTask {
    #[must_use]
    pub fn from_record(task: &TaskRecord) -> Self {
        Self::of_words(task.number, &task.spec.words)
    }

    #[must_use]
    pub fn of_words(task: u64, words: &[u8]) -> TimelineTask {
        titled(task, words)
    }
}

fn titled(task: u64, words: &[u8]) -> TimelineTask {
    let end = skein_lib::bytes::find(words, b"\n").unwrap_or(words.len());
    TimelineTask { task, title: prefix(words.get(..end).expect("first line inside words"), TITLE_BYTES) }
}

pub(crate) fn prefix(words: &[u8], bound: usize) -> Box<[u8]> {
    Box::from(skein_lib::bytes::utf8_prefix(words, bound))
}

/// The storage hook: the deciding owner supplies payload and the extra (validated)
/// stream addresses and publishes the source task in the same decision.
pub fn record(task: &mut TaskRecord, at: Wall, kind: TimelineKind, also: Box<[u64]>, out: &mut Queue<Request>) {
    let title = TimelineTask::from_record(task);
    titled_fact(task, at, title, kind, also, out);
}

fn titled_fact(
    task: &mut TaskRecord,
    at: Wall,
    title: TimelineTask,
    kind: TimelineKind,
    also: Box<[u64]>,
    out: &mut Queue<Request>,
) {
    let progress = task.timeline.get_or_insert(TimelineProgress::earlier());
    progress.last = progress.last.checked_add(1).expect("task timeline identity room");
    let number = progress.last;
    out.push(Request::Save {
        record: Stored::Timeline(Box::new(TimelineFact {
            event: TimelineEvent { number, at, task: title, kind },
            also,
        })),
    });
}

pub(crate) fn own(task: &mut TaskRecord, at: Wall, kind: TimelineKind, out: &mut Queue<Request>) {
    record(task, at, kind, Box::new([]), out);
}

fn direct(task: &TaskRecord) -> Box<[u64]> {
    if let Party::Task(parent) = task.requester
        && !task.is_closer()
    {
        return Box::new([parent]);
    }
    Box::new([])
}

pub(crate) fn started(task: &mut TaskRecord, at: Wall, out: &mut Queue<Request>) {
    let progress = task.timeline.get_or_insert(TimelineProgress::earlier());
    // An accepted start on a earlier first attempt is provably its first. Later
    // earlier claims alone cannot distinguish prior starts from refusals.
    if progress.started.unwrap_or(task.attempt != 1) {
        return;
    }
    progress.started = Some(true);
    record(task, at, TimelineKind::FirstStart, direct(task), out);
}

pub(crate) fn ended(task: &mut TaskRecord, at: Wall, ending: &Ending, out: &mut Queue<Request>) {
    let ending = match ending {
        Ending::Done(_) => TimelineEnding::Done,
        Ending::Failed { .. } => TimelineEnding::Failed,
        Ending::Cancelled { by, .. } => TimelineEnding::Cancelled { by: *by },
    };
    record(task, at, TimelineKind::Ended { ending }, direct(task), out);
}

pub(crate) fn delegated(
    domain: &mut Domain,
    at: Wall,
    number: u64,
    batch: &[New],
    closer: Option<u64>,
    out: &mut Queue<Request>,
) {
    let mut members = List::with_capacity(u32::try_from(batch.len()).expect("admitted batch count"));
    for member in batch {
        if Some(member.number) != closer {
            members.push(titled(member.number, &member.spec.words)).expect("subset of admitted batch");
        }
    }
    if members.is_empty() {
        return;
    }
    let old = domain::record(domain, number).expect("admitted parent live");
    let mut no_old_batch = old.made == 1 && old.ended_delegates == crate::Endings::ZERO;
    for &member in &old.delegates {
        no_old_batch &= Some(member) == closer;
    }
    let task = &mut domain::task_mut(domain, number).expect("admitted parent live").record;
    let progress = task.timeline.get_or_insert(TimelineProgress::earlier());
    let first = !progress.delegated.unwrap_or(!no_old_batch);
    progress.delegated = Some(true);
    own(task, at, TimelineKind::Delegated { first, members: members.into_boxed() }, out);
}

pub(crate) fn hold_actor(domain: &Domain, why: Hold) -> Option<Party> {
    let hold = domain.placed_hold(why.placed()?)?;
    Some(match hold.owner {
        crate::Owner::Party { person } => Party::Person(person),
        crate::Owner::Task { task } => Party::Task(task),
    })
}

#[must_use]
pub fn owned(row: &TimelineFact) -> Option<u64> {
    use skein_lib::length::len_u64;
    let payload = match &row.event.kind {
        TimelineKind::Made { source, .. } => match source {
            Some(source) => len_u64(source.task.title.len()),
            None => 0,
        },
        TimelineKind::Delegated { members, .. } => {
            let mut used = len_u64(size_of_val(&**members));
            for member in members {
                used = used.checked_add(len_u64(member.title.len()))?;
            }
            used
        }
        TimelineKind::Words { snippet, .. } => match snippet {
            Some(text) => len_u64(text.len()),
            None => 0,
        },
        TimelineKind::NeedAsked { question, scope, .. } => question.owned().checked_add(scope.owned())?,
        TimelineKind::NeedAnswered { choice, scope, .. } => {
            len_u64(choice.as_deref().unwrap_or_default().len()).checked_add(scope.owned())?
        }
        TimelineKind::FirstStart
        | TimelineKind::Ended { .. }
        | TimelineKind::Amended { .. }
        | TimelineKind::Held { .. }
        | TimelineKind::Released { .. } => 0,
    };
    len_u64(row.event.task.title.len())
        .checked_add(payload)?
        .checked_add(len_u64(size_of_val(&*row.also)))?
        .checked_add(len_u64(size_of::<TimelineFact>()))
}

pub(crate) fn source(domain: &Domain, creator: Party, actor: Party) -> Option<TimelineSource> {
    let Party::Task(number) = creator else { return None };
    let row = domain::record(domain, number)?;
    let Party::Person(person) = row.requester else { return None };
    if !row.flags.conversation || ![Party::Task(number), Party::Person(person)].contains(&actor) {
        return None;
    }
    Some(TimelineSource { task: TimelineTask::from_record(row), person, project: row.project })
}

/// Older map records prove a making clock but do not record who initiated it.
/// Keep earlier identities apart from the source owner's forward sequence.
#[must_use]
pub fn earlier_made(task: TimelineTask, at: Wall, requester: Party, unchanged: bool) -> TimelineFact {
    let requester = match requester {
        Party::Task(_) | Party::Deployment { .. } => Some(requester),
        Party::Person(_) if unchanged => Some(requester),
        Party::Person(_) => None,
    };
    TimelineFact {
        event: TimelineEvent {
            number: 1 << 63,
            at,
            task,
            kind: TimelineKind::Made { actor: None, requester, source: None },
        },
        also: Box::new([]),
    }
}

/// The map summary proves settlement, not an earlier start or the outcome of an attempt.
#[must_use]
pub fn earlier_ended(task: &crate::TaskSummary) -> TimelineFact {
    let ending = match task.ending {
        crate::SummaryEnding::Done => TimelineEnding::Done,
        crate::SummaryEnding::Failed => TimelineEnding::Failed,
        crate::SummaryEnding::Cancelled { by, .. } => TimelineEnding::Cancelled { by },
    };
    // Summaries with no retained marker default to ordinary. A procedure's
    // old default alone cannot prove it was an ordinary delegate.
    let also: Box<[u64]> = match (task.requester, task.executor) {
        (
            Party::Task(parent),
            crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. },
        ) if !task.is_closer() => Box::new([parent]),
        (
            Party::Task(_) | Party::Person(_) | Party::Deployment { .. },
            crate::Executor::Agent { .. }
            | crate::Executor::Person(_)
            | crate::Executor::Job { .. }
            | crate::Executor::Procedure { .. },
        ) => Box::new([]),
    };
    TimelineFact {
        event: TimelineEvent {
            number: (1 << 63) + 1,
            at: task.ended_at,
            task: TimelineTask { task: task.number, title: task.title.clone() },
            kind: TimelineKind::Ended { ending },
        },
        also,
    }
}
