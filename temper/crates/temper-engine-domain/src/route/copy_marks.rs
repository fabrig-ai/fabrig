//! Invalidate a copy's joined facts (temper/docs/design/domain/copies/following.md, 7).
use super::{Domain, core, forge, forge_route, store, tasks};
use alloc::boxed::Box;
use skein_lib::{List, Map};
use temper_engine_domain_translate::copy_news::following_chat;

/// Inputs of the last live saves, not a second source for copy reads. Kept only
/// for the chats and their work; an activity-only save need not mark a watch.
#[derive(Hash, Debug)]
pub(crate) struct Memory {
    tasks: Map<u64, Saved>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
struct Saved {
    holder: Option<Holder>,
    work: Option<Work>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Holder {
    milestone: u64,
    requester: tasks::Party,
    closed: bool,
}

#[derive(PartialEq, Eq, Hash, Debug)]
struct Work {
    chat: u64,
    milestone: u64,
    requester: tasks::Party,
    waiting: Box<[u64]>,
    questions: Box<[Question]>,
    escalation: Option<(u64, tasks::EscalationHolder)>,
    proposal: Option<(u64, tasks::ProposalHolder)>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
struct Question {
    number: u64,
    answerer: tasks::Party,
    asked: tasks::Party,
    addressed: tasks::Party,
    holder: Option<tasks::EscalationHolder>,
}

impl Memory {
    pub(crate) fn new() -> Self {
        Self { tasks: Map::uncapped() }
    }
}

fn owner(domain: &Domain, row: &tasks::TaskRecord) -> Option<u64> {
    if let Some((chat, _)) = following_chat(domain.tasks(), &domain.forge, row) {
        return Some(chat);
    }
    let chat = domain.forge.linked_copy(row.number)?;
    open(domain, chat).then_some(chat)
}

fn observed(domain: &Domain, row: &tasks::TaskRecord) -> Option<Saved> {
    let holder = domain.forge.copy(row.number).is_some().then_some(Holder {
        milestone: row.milestone,
        requester: row.requester,
        closed: forge_route::copy_closed(row),
    });
    let work = if let Some(chat) = owner(domain, row) { Some(Work::of(row, chat)) } else { None };
    if holder.is_some() || work.is_some() { Some(Saved { holder, work }) } else { None }
}

impl Work {
    fn of(row: &tasks::TaskRecord, chat: u64) -> Self {
        let mut questions = List::with_capacity(u32::try_from(row.questions.len()).expect("bounded questions"));
        for credit in &row.questions {
            let holder = match &credit.offer {
                Some(offer) => Some(offer.holder),
                None => None,
            };
            questions
                .push(Question {
                    number: credit.number,
                    answerer: credit.answerer,
                    asked: credit.asked,
                    addressed: credit.addressed(),
                    holder,
                })
                .expect("one fact per open question");
        }
        let escalation = if let tasks::Escalation::Waiting { holder, revision, .. } = row.escalation {
            Some((revision, holder))
        } else {
            None
        };
        let proposal = if let Some(proposal) = row.proposal.as_ref()
            && let tasks::ProposalState::Pending { holder, .. } = proposal.state
        {
            Some((proposal.number, holder))
        } else {
            None
        };
        Self {
            chat,
            milestone: row.milestone,
            requester: row.requester,
            waiting: row.waiting_on.clone(),
            questions: questions.into_boxed(),
            escalation,
            proposal,
        }
    }
}

pub(super) fn restored(domain: &mut Domain) {
    let mut memory = Memory::new();
    if !domain.forge.copy_tasks().is_empty() {
        for live in domain.tasks().view_tasks() {
            let row = domain.tasks().task(live.number).expect("live task listed");
            if let Some(saved) = observed(domain, row) {
                memory.tasks.insert(row.number, saved).expect("one fact per live task");
            }
        }
    }
    domain.copy_marks = memory;
}

fn open(domain: &Domain, chat: u64) -> bool {
    if let Some(holder) = domain.tasks().task(chat) {
        !forge_route::copy_closed(holder) && domain.forge.copy(chat).is_some()
    } else {
        false
    }
}

pub(super) fn work_changed(domain: &mut Domain, chat: u64) {
    if open(domain, chat) {
        forge_route::marked(domain, &[forge::copy_subject(chat)]);
    }
}

pub(super) fn core_write(domain: &mut Domain, write: &store::Write) {
    if let store::Write::Save(record) = write {
        task_saved(domain, record);
    } else if let store::Write::Erase(core::Key::Tasks(tasks::Key::Stub(task))) = write {
        retained_changed(domain, *task);
    }
}

fn task_saved(domain: &mut Domain, record: &core::Record) {
    if let core::Record::Tasks(tasks::Stored::Live(row)) = record {
        live_saved(domain, row);
    } else if let core::Record::Tasks(tasks::Stored::Ended(row)) = record {
        // A terminal can already be absent from jig's live tree. Its row
        // still names the requester; the last save also covers a move.
        let chat = owner(domain, row);
        let previous = domain.copy_marks.tasks.remove(&row.number);
        let (holder, work) = facts(previous.as_ref());
        if let Some(chat) = chat {
            work_changed(domain, chat);
        }
        if let Some(work) = work
            && Some(work.chat) != chat
        {
            work_changed(domain, work.chat);
        }
        if !closed(holder) && domain.forge.copy(row.number).is_some() {
            holder_changed(domain, row.number);
        }
    } else if let core::Record::Tasks(tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row)) = record
        && let tasks::PersonAction::Amend { task, .. } = row.action
    {
        task_changed(domain, task);
    } else if let core::Record::Tasks(tasks::Stored::Stub(row)) = record {
        retained_changed(domain, row.task);
    }
}

fn holder_changed(domain: &mut Domain, chat: u64) {
    forge_route::marked(domain, &[forge::copy_subject(chat), forge::OFFERS_SUBJECT]);
}

fn live_saved(domain: &mut Domain, row: &tasks::TaskRecord) {
    let next = observed(domain, row);
    if domain.copy_marks.tasks.get(&row.number) == next.as_ref() {
        return;
    }
    let previous = domain.copy_marks.tasks.remove(&row.number);
    let (old_holder, old_work) = facts(previous.as_ref());
    let (new_holder, new_work) = facts(next.as_ref());
    if old_holder != new_holder
        && let Some(holder) = new_holder
        && (!holder.closed || !closed(old_holder))
    {
        holder_changed(domain, row.number);
    }
    if old_work != new_work {
        if let Some(work) = old_work {
            work_changed(domain, work.chat);
        }
        if let Some(work) = new_work
            && match old_work {
                Some(previous) => previous.chat != work.chat,
                None => true,
            }
        {
            work_changed(domain, work.chat);
        }
    }
    if let Some(next) = next {
        domain.copy_marks.tasks.insert(row.number, next).expect("one fact per live task");
    }
}

fn facts(saved: Option<&Saved>) -> (Option<Holder>, Option<&Work>) {
    match saved {
        Some(saved) => (saved.holder, saved.work.as_ref()),
        None => (None, None),
    }
}

fn closed(holder: Option<Holder>) -> bool {
    match holder {
        Some(holder) => holder.closed,
        None => false,
    }
}

fn task_changed(domain: &mut Domain, task: u64) {
    if let Some(row) = domain.tasks().task(task) {
        if let Some(chat) = owner(domain, row) {
            work_changed(domain, chat);
        }
    } else {
        retained_changed(domain, task);
    }
}

/// Some of the root's terminal facts outlive its requester link. The copy
/// retains that root by number, but not the ancestry of an archived child.
fn retained_changed(domain: &mut Domain, task: u64) {
    for chat in domain.forge.copy_tasks() {
        if let Some(copy) = domain.forge.copy(chat)
            && copy.started(task)
        {
            work_changed(domain, chat);
        }
    }
}

pub(super) fn forge_saved(domain: &mut Domain, record: &forge::Stored) {
    // Cold change inputs are saved with the hot part; logs are not read by the copy.
    if let forge::Stored::ChangeHot(row) = record {
        task_changed(domain, row.task);
    } else if let forge::Stored::Milestone(row) = record {
        task_changed(domain, row.task);
    } else if let forge::Stored::Issue(row) = record {
        task_changed(domain, row.goal);
    } else if let forge::Stored::Red(row) = record {
        task_changed(domain, row.goal);
    } else if let forge::Stored::Decided(row) = record
        && row.answered.is_some()
    {
        work_changed(domain, row.task);
    }
}

pub(super) fn forge_erased(domain: &mut Domain, key: &forge::Key) {
    // An erased judgement carries its chat separately, before the row goes away.
    if let forge::Key::ChangeHot(task)
    | forge::Key::Milestone(task)
    | forge::Key::Issue(task)
    | forge::Key::Red { goal: task, .. } = key
    {
        task_changed(domain, *task);
    }
}
