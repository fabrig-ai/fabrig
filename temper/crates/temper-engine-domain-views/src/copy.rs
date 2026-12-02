//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use alloc::boxed::Box;
use jig_domain_contract::parts::{EndedCounts, TaskFacts};
use jig_domain_core_vocabulary::{documents, reads::NeedFacts, tasks};
use skein_lib::{List, Map, Wall, bytes};
use temper_engine_domain_forge as forge;

mod work;

/// The party's answers for one copy, joined with the forge's own records.
#[derive(Debug)]
pub struct Copies<'a> {
    pub forge: &'a forge::Domain,
    pub depth: u32,
    pub tasks: &'a Map<u64, Task>,
    pub needs: &'a [NeedFacts],
    pub own: bool,
}

/// Only the task facts used by the copy, without the rest of the document or parts ask.
#[derive(Debug, Hash)]
pub struct Task {
    pub project: u32,
    pub title: Box<[u8]>,
    pub ended: bool,
    pub status: Option<tasks::Status>,
    pub held: bool,
    pub executor: tasks::Executor,
    pub pending: Box<[u64]>,
    pub requester_numbers: Box<[u64]>,
    pub live_delegates: u32,
    pub delegates: Box<[u64]>,
    pub counts: EndedCounts,
}

impl Task {
    #[must_use]
    pub fn from_answer(row: &documents::Task, facts: TaskFacts, kept: Option<&tasks::RunContext>) -> Self {
        if let Some(kept) = kept
            && row.project == kept.project
            && row.chip.phase != documents::PhaseLine::Ended
        {
            let mut task = Self::from_context(kept);
            task.title = title(&row.chip.title.bytes);
            task.pending = facts.pending;
            task.requester_numbers = facts.requester_numbers;
            task.live_delegates = facts.live_delegates;
            task.delegates = delegates(task.executor, facts.delegates);
            return task;
        }
        let ended = row.chip.phase == documents::PhaseLine::Ended;
        let status = if let documents::PhaseLine::Closing(_) | documents::PhaseLine::Ended = row.chip.phase {
            read_status(row.chip.details.ending.as_ref())
        } else {
            None
        };
        let held = if let Some(hold) = facts.hold { hold.why != tasks::Hold::Circle } else { false };
        Self {
            project: row.project,
            title: title(&row.chip.title.bytes),
            ended,
            status,
            held,
            executor: facts.executor,
            pending: facts.pending,
            requester_numbers: facts.requester_numbers,
            live_delegates: facts.live_delegates,
            delegates: if ended { Box::new([]) } else { delegates(facts.executor, facts.delegates) },
            counts: facts.ended,
        }
    }

    /// A known live procedure for which the view needs no fresh counts or waits.
    #[must_use]
    #[expect(clippy::match_like_matches_macro, reason = "step code matches phases without the macro")]
    fn from_context(row: &tasks::RunContext) -> Self {
        let ending = match &row.phase {
            tasks::Phase::Closing(closing) => Some(&closing.ending),
            tasks::Phase::Ended(ending) => Some(ending),
            tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Held { .. } => None,
        };
        let status = match ending {
            Some(tasks::Ending::Done(_)) => Some(tasks::Status::Done),
            Some(tasks::Ending::Failed { .. }) => Some(tasks::Status::Failed),
            Some(tasks::Ending::Cancelled { .. }) => Some(tasks::Status::Cancelled),
            None => None,
        };
        let ended = if let tasks::Phase::Ended(_) = row.phase { true } else { false };
        let held = if let tasks::Phase::Held { why, .. } = row.phase { why != tasks::Hold::Circle } else { false };
        Self {
            project: row.project,
            title: Box::new([]),
            ended,
            status,
            held,
            executor: row.executor,
            pending: Box::new([]),
            requester_numbers: Box::new([]),
            live_delegates: 0,
            delegates: Box::new([]),
            counts: EndedCounts {
                done: row.ended_delegates.done,
                failed: row.ended_delegates.failed,
                cancelled: Some(row.ended_delegates.cancelled),
            },
        }
    }
}

#[must_use]
pub fn title(text: &[u8]) -> Box<[u8]> {
    bytes::copy_of(bytes::utf8_prefix(text, 240))
}

fn delegates(executor: tasks::Executor, delegates: List<jig_domain_contract::parts::RelatedTask>) -> Box<[u64]> {
    if !tasks::gathering::executor(executor) {
        return Box::new([]);
    }
    let mut numbers = List::with_capacity(delegates.len());
    for child in &delegates {
        numbers.push(child.number).expect("one per delegate");
    }
    numbers.into_boxed()
}

const fn read_status(ending: Option<&documents::Ending>) -> Option<tasks::Status> {
    match ending {
        Some(documents::Ending::Done(_)) => Some(tasks::Status::Done),
        Some(documents::Ending::Failed(_)) => Some(tasks::Status::Failed),
        Some(documents::Ending::Cancelled { .. }) => Some(tasks::Status::Cancelled),
        None => None,
    }
}

/// The accepted work roots that need a read; a starting checkpoint belongs to the forge.
#[must_use]
pub fn roots(copy: &forge::CopyRecord) -> List<u64> {
    let mut roots = List::with_capacity(forge::COPY_OFFER_HISTORY.saturating_add(forge::COPY_EXIT_LIMIT));
    for old in &copy.older_offers {
        if let (Some(task), Some(_)) = (old.started, &old.way)
            && copy.milestone_start(old.number).is_none()
        {
            roots.push(task).expect("bounded offer history");
        }
    }
    for entry in &copy.offers {
        let offer = &entry.offer;
        if let (Some(task), Some(_)) = (offer.state.started(), &offer.way)
            && copy.milestone_start(offer.number).is_none()
        {
            roots.push(task).expect("bounded current offers");
        }
    }
    roots
}

#[must_use]
pub fn offers(forge: &forge::Domain, wall: Wall, party: u64, chats: &[u64]) -> forge::Offers {
    forge.offers(party, chats, wall)
}

/// Compose the live and retained work of an admitted copy document.
#[must_use]
pub fn started(
    domain: &Copies<'_>,
    copy: &forge::CopyRecord,
    project: u32,
    reader: u64,
) -> Box<[forge::CopyStartedView]> {
    work::read(domain, copy, project, reader)
}
