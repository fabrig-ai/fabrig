//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use alloc::boxed::Box;
use jig_domain_contract::parts::{EndedCounts, TaskFacts};
use jig_domain_core::reads::{Answer, ApplicationFacts};
use jig_domain_core_vocabulary::{documents, people, reads::NeedFacts, tasks, views::End};
use skein_lib::{List, Map, Wall, bytes};
use temper_engine_domain_forge as forge;

pub mod chats;
pub mod gathering;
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

fn has_standing_offer(copy: &forge::CopyRecord) -> bool {
    if let Some(offer) = &copy.offer
        && offer.state == forge::CopyOfferState::Standing
    {
        return true;
    }
    for row in &copy.offers {
        if row.offer.state == forge::CopyOfferState::Standing {
            return true;
        }
    }
    false
}

/// Facts needed to join a copy with the party's answer for its live holder.
///
/// # Errors
/// Refuses a task the party cannot see in this scope or whose holder facts are gone.
pub fn holder_answer<'a>(
    forge: &forge::Domain,
    scope: people::ApplicationScope,
    task: u64,
    answer: &'a Answer,
    facts: Option<&ApplicationFacts>,
) -> Result<(&'a documents::Task, u64), End> {
    let Some(row) = crate::task_lineage::live_task(answer) else {
        if let Answer::None(_) = answer
            && forge.copy(task).is_some()
        {
            return Err(End::NotAllowed);
        }
        return Err(End::Gone);
    };
    match scope {
        people::ApplicationScope::Project(project) if project == row.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => return Err(End::NotAllowed),
    }
    let Some(ApplicationFacts::Task(facts)) = facts else { return Err(End::Gone) };
    let Some(root) = facts.root else { return Err(End::Gone) };
    Ok((row, root))
}

/// The holder's person; the forge's held context takes precedence over the task document.
#[must_use]
pub fn holder_person(forge: &forge::Domain, task: u64, row: &documents::Task) -> Option<u64> {
    if let Some(kept) = forge.holding_context(task) { chats::context_person(kept) } else { chats::document_person(row) }
}

#[must_use]
pub fn unlanded_change(record: &forge::CopyRecord) -> Option<u64> {
    match record.change {
        Some(change) if !change.landed => Some(change.task),
        Some(_) | None => None,
    }
}

/// Add the linked change's ask to the holder's read, leaving closed copies closed.
pub fn join_ask(view: &mut forge::CopyView, ask: forge::CopyAsk) {
    let mut asks = List::with_capacity(2);
    for previous in core::mem::replace(&mut view.asks, Box::new([])) {
        asks.push(previous).expect("at most one holder ask");
    }
    asks.push(ask).expect("one linked change ask");
    view.asks = asks.into_boxed();
    if view.state != forge::CopyState::Closed {
        view.state = forge::CopyState::AsksYou;
    }
}

/// The task whose lineage places this need within a copy's work.
#[must_use]
pub fn need_task(forge: &forge::Domain, chat: u64, need: &NeedFacts) -> Option<u64> {
    match need.entry.kind {
        people::EntryKind::Question { .. } => need.asker,
        people::EntryKind::Proposal { .. } | people::EntryKind::Escalation { .. } => Some(need.entry.task),
        people::EntryKind::PersonTask => Some(forge.chat_card(chat, need.entry.task)?.asker),
        people::EntryKind::Words { .. } | people::EntryKind::Reply { .. } | people::EntryKind::ChatReply { .. } => None,
    }
}

/// The project to check in the frame, or whether the chat needs a party task read.
#[derive(Debug)]
pub enum OfferProject {
    Hidden,
    Unknown,
    Known(u32),
}

#[must_use]
pub fn offer_project(forge: &forge::Domain, task: u64, party: u64) -> OfferProject {
    let record = forge.copy(task).expect("named copy");
    if !has_standing_offer(record) {
        return OfferProject::Hidden;
    }
    let Some(row) = forge.holding_context(task) else { return OfferProject::Unknown };
    if chats::context_person(row) == Some(party) { OfferProject::Known(row.project) } else { OfferProject::Hidden }
}

#[must_use]
pub fn in_frame(frame: &documents::Frame, project: u32) -> bool {
    for row in &frame.projects {
        if row.project == project {
            return true;
        }
    }
    false
}
