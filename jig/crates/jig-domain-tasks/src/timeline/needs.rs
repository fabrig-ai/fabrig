//! Exposure snapshots and the task owner's accepted resolutions (domain/tasks/history.md, 2).
use super::{TimelineKind, TimelineProgress, TimelineTask, prefix, titled_fact};
use crate::{
    Active, Domain, Executor, Hold, Party, PersonAddress, Phase, ProposalKind, Request, Stored, TaskRecord, domain,
};
use alloc::boxed::Box;
use skein_lib::{List, Queue, Wall, length::len_u64};

const WORD_BYTES: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NeedObject {
    Question { message: u64 },
    PersonTask,
    Proposal { number: u64 },
    Escalation { revision: u64 },
}

/// The exact link from the first exposed Inbox row, independent of the asking task.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NeedIdentity {
    pub task: u64,
    pub object: NeedObject,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NeedText {
    pub bytes: Box<[u8]>,
    pub cut: bool,
}

impl NeedText {
    #[must_use]
    pub fn from_words(words: &[u8], bound: u32) -> Self {
        let bytes = if skein_lib::bytes::is_utf8(words) {
            prefix(words, WORD_BYTES.min(skein_lib::length::usize_of(bound)))
        } else {
            Box::new([])
        };
        Self { cut: bytes.len() < words.len(), bytes }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PersonForm {
    Words,
    Choice,
    Approval,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum NeedQuestion {
    Question { words: NeedText },
    PersonTask { words: NeedText, form: PersonForm },
    Proposal { reason: NeedText, kind: ProposalKind },
    Escalation { why: Hold },
}

impl NeedQuestion {
    pub(super) fn owned(&self) -> u64 {
        match self {
            Self::Question { words } | Self::PersonTask { words, .. } | Self::Proposal { reason: words, .. } => {
                len_u64(words.bytes.len())
            }
            Self::Escalation { .. } => 0,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NeedScope {
    pub project: u32,
    pub audience: Box<[PersonAddress]>,
}

impl NeedScope {
    pub(super) fn owned(&self) -> u64 {
        len_u64(size_of_val(&*self.audience))
    }
}

/// Kept only while this need could resolve. A pass or requester move does not
/// replace the key, audience, title or ancestry at first exposure.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Exposure {
    pub need: NeedIdentity,
    pub title: Box<[u8]>,
    pub also: Box<[u64]>,
    pub scope: NeedScope,
}

impl TimelineProgress {
    pub(crate) fn owned(&self) -> Option<u64> {
        let mut bytes = len_u64(size_of_val(&*self.open));
        for exposure in &self.open {
            bytes = bytes
                .checked_add(len_u64(exposure.title.len()))?
                .checked_add(len_u64(size_of_val(&*exposure.also)))?
                .checked_add(exposure.scope.owned())?;
        }
        Some(bytes)
    }
}

impl Domain {
    /// Record the projection's first person-facing route. The task owner rechecks
    /// that the need can still resolve and owns the sequence and ancestry.
    pub fn expose_need(
        &mut self,
        asker: u64,
        need: NeedIdentity,
        question: NeedQuestion,
        scope: NeedScope,
        at: Wall,
        out: &mut Queue<Request>,
    ) {
        let Some(row) = domain::record(self, asker) else { return };
        if scope.project != row.project || scope.audience.is_empty() || !current(row, need.object) {
            return;
        }
        if let Some(progress) = &row.timeline
            && has_exposure(&progress.open, need.object)
        {
            return;
        }
        let also = ancestry(self, row);
        let task = domain::task_mut(self, asker).expect("live need owner");
        let title = TimelineTask::from_record(&task.record);
        let progress = task.record.timeline.get_or_insert(TimelineProgress::earlier());
        let count = u32::try_from(progress.open.len()).expect("bounded exposed needs");
        let mut open = List::with_capacity(count.checked_add(1).expect("one new exposed need"));
        for exposure in core::mem::replace(&mut progress.open, Box::new([])) {
            open.push(exposure).expect("one per open need");
        }
        open.push(Exposure { need, title: title.title.clone(), also: also.clone(), scope: scope.clone() })
            .expect("one per open need");
        progress.open = open.into_boxed();
        titled_fact(&mut task.record, at, title, TimelineKind::NeedAsked { need, question, scope }, also, out);
        if let Some(published) = &mut task.published {
            published.timeline.clone_from(&task.record.timeline);
        }
        out.push(Request::Save { record: Stored::Live(Box::new(task.record.clone())) });
    }
}

fn ancestry(domain: &Domain, row: &TaskRecord) -> Box<[u64]> {
    let mut list = List::with_capacity(row.depth);
    let mut requester = row.requester;
    for _ in 0..row.depth {
        let Party::Task(parent) = requester else { break };
        let Some(row) = domain::record(domain, parent) else { break };
        list.push(parent).expect("bounded requester ancestry");
        requester = row.requester;
    }
    list.into_boxed()
}

fn current(row: &TaskRecord, object: NeedObject) -> bool {
    match object {
        NeedObject::Question { message } => {
            for credit in &row.questions {
                if credit.number == message {
                    return true;
                }
            }
            false
        }
        NeedObject::PersonTask => {
            if let Executor::Person(_) = row.executor() {
                row.person_answer().is_none()
                    && match row.phase {
                        Phase::Active(Active::Due | Active::Idle) | Phase::Held { .. } | Phase::Waiting => true,
                        Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
                    }
            } else {
                false
            }
        }
        NeedObject::Proposal { number } => match &row.proposal {
            Some(proposal) => proposal.number == number,
            None => false,
        },
        NeedObject::Escalation { revision } => row.revisions.hold == revision && matches_held(&row.phase),
    }
}

fn matches_held(phase: &Phase) -> bool {
    match phase {
        Phase::Held { .. } => true,
        Phase::Waiting | Phase::Active(_) | Phase::Closing(_) | Phase::Ended(_) => false,
    }
}

pub(crate) fn prune(row: &mut TaskRecord) {
    let Some(progress) = &row.timeline else { return };
    let mut stale = false;
    for exposure in &progress.open {
        if !current(row, exposure.need.object) {
            stale = true;
            break;
        }
    }
    if !stale {
        return;
    }
    let mut kept = List::with_capacity(u32::try_from(progress.open.len()).expect("bounded exposed needs"));
    for exposure in &progress.open {
        if current(row, exposure.need.object) {
            kept.push(exposure.clone()).expect("retained subset fits");
        }
    }
    row.timeline.as_mut().expect("exposed needs").open = kept.into_boxed();
}

fn has_exposure(open: &[Exposure], object: NeedObject) -> bool {
    for exposure in open {
        if exposure.need.object == object {
            return true;
        }
    }
    false
}

pub(crate) fn answered(
    task: &mut TaskRecord,
    object: NeedObject,
    actor: Party,
    choice: Option<&[u8]>,
    at: Wall,
    out: &mut Queue<Request>,
) {
    let Some(progress) = &mut task.timeline else { return };
    if !has_exposure(&progress.open, object) {
        return;
    }
    let mut kept = List::with_capacity(u32::try_from(progress.open.len()).expect("bounded exposed needs"));
    let mut found = None;
    for exposure in core::mem::replace(&mut progress.open, Box::new([])) {
        if exposure.need.object == object {
            found = Some(exposure);
        } else {
            kept.push(exposure).expect("retained subset fits");
        }
    }
    progress.open = kept.into_boxed();
    let Exposure { need, title, also, scope } = found.expect("one first exposure");
    let title = TimelineTask { task: task.number, title };
    let choice = match choice {
        Some(label) => Some(Box::from(label)),
        None => None,
    };
    let kind = TimelineKind::NeedAnswered { need, actor, choice, scope };
    titled_fact(task, at, title, kind, also, out);
}
