//! Positions for single reads, retained with the task (protocol/store/README.md, 10.7).
use crate::{
    Change, Domain, History, Limits, MessageFamily, Party, Proposal, ProposalState, Request, Spoken, Stored,
    TaskRecord, Word,
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Map, Queue, Wall};

/// A question this task heard and the positions of its original lines.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionLine {
    pub message: u64,
    pub line: u64,
    pub answer: Option<AnswerLine>,
    pub resolution: Option<QuestionResolution>,
    pub holding: Option<HoldingState>,
}

/// A holder's progress on a holding (jig/docs/design/domain/tasks/holdings.md, 4–6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HoldingState {
    pub heard: Option<Heard>,
    pub reminder: Option<u64>,
    pub reminded: bool,
    pub deferral: Option<Deferral>,
    pub mark: Option<Wall>,
}

impl HoldingState {
    pub const EMPTY: Self = Self { heard: None, reminder: None, reminded: false, deferral: None, mark: None };
}

/// The attempt and instant crediting a holding as heard (jig/docs/design/domain/tasks/holdings.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Heard {
    pub attempt: u32,
    pub at: Wall,
}

impl Heard {
    /// A stored seen fact without a receipt. With no mark, restore dates it at the restore wall.
    pub const LEGACY_SEEN: Self = Self { attempt: 0, at: Wall::EPOCH };
}

/// The wait named by a holder, and its pending met entry (jig/docs/design/domain/tasks/deferrals.md, 3 and 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Deferral {
    pub until: crate::DeferUntil,
    pub words: Box<[u8]>,
    pub since: Wall,
    pub attempt: u32,
    pub condition: Option<u64>,
    pub met: Option<u64>,
}

/// Kept with the first holder's position for late answers from either holder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionResolution {
    pub by: crate::QuestionAnswerer,
    pub first: crate::QuestionAnswerer,
    pub holder: Option<crate::EscalationHolder>,
    pub notice: Option<QuestionAnswerNotice>,
}

/// A virtual notice where the first task kept no room for a person's answer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct QuestionAnswerNotice {
    pub number: u64,
    pub at: Wall,
    pub words: Box<[u8]>,
}

/// The task and position where a question's first answer was heard.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AnswerLine {
    pub task: u64,
    pub position: u64,
}

/// The history revision retaining one decided task proposal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProposalRow {
    pub proposal: u64,
    pub revision: u64,
}

pub(crate) fn message(task: &mut TaskRecord, word: &Word, bound: u32) {
    match crate::message_family(&word.kind) {
        MessageFamily::Spoken(Spoken::Question) => question(task, word.number, task.activity, bound),
        MessageFamily::Spoken(Spoken::Answer { question }) => match word.from {
            Party::Person(_) => {
                let _first = answer(task, question, AnswerLine { task: task.number, position: task.activity });
            }
            Party::Task(_) | Party::Deployment { .. } => {}
        },
        MessageFamily::Spoken(Spoken::Words)
        | MessageFamily::Hint(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => {}
    }
}

/// Retain a question's existing history position, including when Move carries it.
pub(crate) fn question(task: &mut TaskRecord, message: u64, position: u64, bound: u32) {
    let mut kept = List::with_capacity(bound);
    kept.push(QuestionLine { message, line: position, answer: None, resolution: None, holding: None })
        .expect("one question fits");
    for answered in [false, true] {
        for line in &task.question_lines {
            if line.answer.is_some() != answered {
                continue;
            }
            if kept.room() == 0 {
                assert!(answered, "unanswered question admitted within its bound");
                break;
            }
            kept.push(line.clone()).expect("bounded question positions");
        }
    }
    task.question_lines = kept.into_boxed();
    order_questions(task);
}

pub(crate) fn proposal(task: &mut TaskRecord, number: u64, bound: u32) {
    let mut kept = List::with_capacity(bound);
    kept.push(ProposalRow { proposal: number, revision: task.revision }).expect("one proposal fits");
    for row in &task.proposal_rows {
        if kept.room() == 0 {
            break;
        }
        if row.proposal != number {
            kept.push(*row).expect("bounded proposal positions");
        }
    }
    task.proposal_rows = kept.into_boxed();
}

pub(crate) fn history(
    domain: &mut Domain,
    env: &Env<Limits>,
    proposal: Proposal,
    by: Party,
    change: Change,
    out: &mut Queue<Request>,
) {
    let task = crate::domain::task_mut(domain, proposal.proposer).expect("proposal task live");
    task.record.revision = task.record.revision.checked_add(1).expect("proposal revision preflighted");
    let revision = task.record.revision;
    match proposal.state {
        ProposalState::Accepted { .. } | ProposalState::Rejected { .. } | ProposalState::Withdrawn => {
            crate::positions::proposal(&mut task.record, proposal.number, env.limits.inbox_messages);
        }
        ProposalState::Pending { .. } => {}
    }
    crate::activity::append(
        &mut task.record,
        env.wall,
        crate::Line::Decided {
            revision,
            proposal: Some(crate::DecidedProposal { number: proposal.number, made: change == Change::Proposed }),
        },
        out,
    );
    out.push(Request::Save {
        record: Stored::History(History {
            task: proposal.proposer,
            revision: task.record.revision,
            by,
            change,
            reason: proposal.reason.clone(),
            proposal: Some(Box::new(proposal)),
            at: env.wall,
            amendment: None,
        }),
    });
}

fn answer(task: &mut TaskRecord, question: u64, heard: AnswerLine) -> bool {
    for line in &mut task.question_lines {
        if line.message == question && line.answer.is_none() {
            line.answer = Some(heard);
            order_questions(task);
            return true;
        }
    }
    false
}

fn order_questions(task: &mut TaskRecord) {
    let capacity = u32::try_from(task.question_lines.len()).expect("bounded question positions");
    let mut ordered = Map::with_capacity(capacity);
    for line in &task.question_lines {
        ordered
            .insert((line.answer.is_some(), core::cmp::Reverse(line.line)), line.clone())
            .expect("unique question positions");
    }
    let mut kept = List::with_capacity(capacity);
    for (_, line) in &ordered {
        kept.push(line.clone()).expect("same bounded positions");
    }
    task.question_lines = kept.into_boxed();
}

pub(crate) fn settle(task: &mut TaskRecord, question: u64, heard: AnswerLine, resolution: QuestionResolution) -> bool {
    for line in &mut task.question_lines {
        if line.message == question
            && line.resolution.is_none()
            && (line.answer.is_none() || line.answer == Some(heard))
        {
            line.answer = Some(heard);
            line.resolution = Some(resolution);
            order_questions(task);
            return true;
        }
    }
    false
}
