//! Translate saved task and forge facts to copy watch marks (temper/docs/design/domain/copies/following.md, 7).
use crate::copy_news::following_chat;
use alloc::boxed::Box;
use jig_domain_core::{self as core, engine::store};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map};
use temper_engine_domain_forge as forge;

/// Inputs of the last live saves, not a second source for copy reads. Kept only
/// for the chats and their work; an activity-only save need not mark a watch.
#[derive(Hash, Debug)]
pub struct Memory {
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

/// A chat's joined work changed, or its own state changed (also marking offers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Copy(u64),
    CopyAndOffers(u64),
}

impl Memory {
    #[must_use]
    pub fn empty() -> Self {
        Self { tasks: Map::uncapped() }
    }

    #[must_use]
    pub fn restored(tasks: &tasks::Domain, forge: &forge::Domain) -> Self {
        let mut memory = Self::empty();
        if !forge.copy_tasks().is_empty() {
            for live in tasks.view_tasks() {
                let row = tasks.task(live.number).expect("live task listed");
                if let Some(saved) = observed(tasks, forge, row) {
                    memory.tasks.insert(row.number, saved).expect("one fact per live task");
                }
            }
        }
        memory
    }

    pub fn core_write(&mut self, tasks: &tasks::Domain, forge: &forge::Domain, write: &store::Write) -> List<Mark> {
        let mut marks = List::uncapped();
        if let store::Write::Save(core::Record::Tasks(record)) = write {
            self.task_saved(tasks, forge, record, &mut marks);
        } else if let store::Write::Erase(core::Key::Tasks(tasks::Key::Stub(task))) = write {
            retained_changed(tasks, forge, *task, &mut marks);
        }
        marks
    }

    fn task_saved(
        &mut self,
        tasks: &tasks::Domain,
        forge: &forge::Domain,
        record: &tasks::Stored,
        marks: &mut List<Mark>,
    ) {
        if let tasks::Stored::Live(row) = record {
            self.live_saved(tasks, forge, row, marks);
        } else if let tasks::Stored::Ended(row) = record {
            // A terminal can already be absent from jig's live tree. Its row
            // still names the requester; the last save also covers a move.
            let chat = owner(tasks, forge, row);
            let previous = self.tasks.remove(&row.number);
            let (holder, work) = facts(previous.as_ref());
            work_changed_pair(tasks, forge, chat, work, marks);
            if !closed(holder) && forge.copy(row.number).is_some() {
                push(marks, Mark::CopyAndOffers(row.number));
            }
        } else if let tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row) = record
            && let tasks::PersonAction::Amend { task, .. } = row.action
        {
            task_changed(tasks, forge, task, marks);
        } else if let tasks::Stored::Stub(row) = record {
            retained_changed(tasks, forge, row.task, marks);
        }
    }

    fn live_saved(
        &mut self,
        tasks: &tasks::Domain,
        forge: &forge::Domain,
        row: &tasks::TaskRecord,
        marks: &mut List<Mark>,
    ) {
        let next = observed(tasks, forge, row);
        if self.tasks.get(&row.number) == next.as_ref() {
            return;
        }
        let previous = self.tasks.remove(&row.number);
        let (old_holder, old_work) = facts(previous.as_ref());
        let (new_holder, new_work) = facts(next.as_ref());
        if old_holder != new_holder
            && let Some(holder) = new_holder
            && (!holder.closed || !closed(old_holder))
        {
            push(marks, Mark::CopyAndOffers(row.number));
        }
        if old_work != new_work {
            let mut old_chat = None;
            if let Some(work) = old_work {
                old_chat = Some(work.chat);
            }
            work_changed_pair(tasks, forge, old_chat, new_work, marks);
        }
        if let Some(next) = next {
            self.tasks.insert(row.number, next).expect("one fact per live task");
        }
    }
}

fn owner(tasks: &tasks::Domain, forge: &forge::Domain, row: &tasks::TaskRecord) -> Option<u64> {
    if let Some((chat, _)) = following_chat(tasks, forge, row) {
        return Some(chat);
    }
    let chat = forge.linked_copy(row.number)?;
    open(tasks, forge, chat).then_some(chat)
}

fn observed(tasks: &tasks::Domain, forge: &forge::Domain, row: &tasks::TaskRecord) -> Option<Saved> {
    let holder = forge.copy(row.number).is_some().then_some(Holder {
        milestone: row.milestone,
        requester: row.requester,
        closed: forge::copy_closed(&row.phase, row.grace.is_some()),
    });
    if let Some(chat) = owner(tasks, forge, row) {
        Some(Saved { holder, work: Some(Work::of(row, chat)) })
    } else if holder.is_some() {
        Some(Saved { holder, work: None })
    } else {
        None
    }
}

impl Work {
    fn of(row: &tasks::TaskRecord, chat: u64) -> Self {
        let mut questions = List::with_capacity(u32::try_from(row.questions.len()).expect("bounded questions"));
        for credit in &row.questions {
            let mut question = Question {
                number: credit.number,
                answerer: credit.answerer,
                asked: credit.asked,
                addressed: credit.addressed(),
                holder: None,
            };
            if let Some(offer) = &credit.offer {
                question.holder = Some(offer.holder);
            }
            questions.push(question).expect("one fact per open question");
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

fn open(tasks: &tasks::Domain, forge: &forge::Domain, chat: u64) -> bool {
    if let Some(holder) = tasks.task(chat) {
        !forge::copy_closed(&holder.phase, holder.grace.is_some()) && forge.copy(chat).is_some()
    } else {
        false
    }
}

fn push(marks: &mut List<Mark>, mark: Mark) {
    marks.push(mark).expect("marks fit the live copies");
}

fn mark_work(tasks: &tasks::Domain, forge: &forge::Domain, chat: u64, marks: &mut List<Mark>) {
    if let Some(mark) = work_changed(tasks, forge, chat) {
        push(marks, mark);
    }
}

fn work_changed_pair(
    tasks: &tasks::Domain,
    forge: &forge::Domain,
    chat: Option<u64>,
    other: Option<&Work>,
    marks: &mut List<Mark>,
) {
    if let Some(chat) = chat {
        mark_work(tasks, forge, chat, marks);
    }
    if let Some(work) = other
        && Some(work.chat) != chat
    {
        mark_work(tasks, forge, work.chat, marks);
    }
}

fn task_changed(tasks: &tasks::Domain, forge: &forge::Domain, task: u64, marks: &mut List<Mark>) {
    if let Some(row) = tasks.task(task) {
        if let Some(chat) = owner(tasks, forge, row) {
            mark_work(tasks, forge, chat, marks);
        }
    } else {
        retained_changed(tasks, forge, task, marks);
    }
}

// A copy retains the terminal root's number, but not an archived child's ancestry.
fn retained_changed(tasks: &tasks::Domain, forge: &forge::Domain, task: u64, marks: &mut List<Mark>) {
    for chat in forge.copy_tasks() {
        if let Some(copy) = forge.copy(chat)
            && copy.started(task)
        {
            mark_work(tasks, forge, chat, marks);
        }
    }
}

#[must_use]
pub fn work_changed(tasks: &tasks::Domain, forge: &forge::Domain, chat: u64) -> Option<Mark> {
    open(tasks, forge, chat).then_some(Mark::Copy(chat))
}

#[must_use]
pub fn forge_saved(tasks: &tasks::Domain, forge: &forge::Domain, record: &forge::Stored) -> List<Mark> {
    let mut marks = List::uncapped();
    // Cold change inputs are saved with the hot part; logs are not read by the copy.
    if let forge::Stored::ChangeHot(row) = record {
        task_changed(tasks, forge, row.task, &mut marks);
    } else if let forge::Stored::Milestone(row) = record {
        task_changed(tasks, forge, row.task, &mut marks);
    } else if let forge::Stored::Issue(row) = record {
        task_changed(tasks, forge, row.goal, &mut marks);
    } else if let forge::Stored::Red(row) = record {
        task_changed(tasks, forge, row.goal, &mut marks);
    } else if let forge::Stored::Decided(row) = record
        && row.answered.is_some()
    {
        mark_work(tasks, forge, row.task, &mut marks);
    }
    marks
}

#[must_use]
pub fn forge_erased(tasks: &tasks::Domain, forge: &forge::Domain, key: &forge::Key) -> List<Mark> {
    let mut marks = List::uncapped();
    // An erased judgement carries its chat separately, before the row goes away.
    if let forge::Key::ChangeHot(task)
    | forge::Key::Milestone(task)
    | forge::Key::Issue(task)
    | forge::Key::Red { goal: task, .. } = key
    {
        task_changed(tasks, forge, *task, &mut marks);
    }
    marks
}
