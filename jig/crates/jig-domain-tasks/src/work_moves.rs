//! Compare task work across a decision before telling standing write holders.

use crate::{
    Domain, Escalation, EscalationHolder, Holding, Party, PersonAction, ProposalHolder, ProposalState, Request, Stored,
    TaskRecord, domain::record, holds,
};
use alloc::boxed::Box;
use jig_domain_contract::resources::Ask;
use skein_lib::{List, Map, Queue, Set};

#[derive(Hash, Debug)]
pub(crate) struct Change {
    before: Option<Facts>,
    ended: Option<(Party, u32)>,
    amended: bool,
}

#[derive(PartialEq, Eq, Hash, Debug)]
struct Facts {
    milestone: u64,
    requester: Party,
    waiting: Box<[u64]>,
    questions: Box<[Question]>,
    escalation: Option<(u64, EscalationHolder)>,
    proposal: Option<(u64, ProposalHolder)>,
}

#[derive(PartialEq, Eq, Hash, Debug)]
struct Question {
    number: u64,
    answerer: Party,
    asked: Party,
    addressed: Party,
    holder: Option<EscalationHolder>,
}

impl Facts {
    fn of(row: &TaskRecord) -> Self {
        let mut questions = List::with_capacity(u32::try_from(row.questions.len()).expect("bounded questions"));
        for credit in &row.questions {
            let holder = if let Some(offer) = &credit.offer { Some(offer.holder) } else { None };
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
        let escalation = if let Escalation::Waiting { holder, revision, .. } = row.escalation {
            Some((revision, holder))
        } else {
            None
        };
        let proposal = if let Some(proposal) = row.proposal.as_ref()
            && let ProposalState::Pending { holder, .. } = proposal.state
        {
            Some((proposal.number, holder))
        } else {
            None
        };
        Self {
            milestone: row.milestone,
            requester: row.requester,
            waiting: row.waiting_on.clone(),
            questions: questions.into_boxed(),
            escalation,
            proposal,
        }
    }
}

pub(crate) fn saved(changes: &mut Map<u64, Change>, before: Option<&TaskRecord>, row: &TaskRecord) {
    if changes.contains_key(&row.number) {
        return;
    }
    let before = if let Some(before) = before {
        // Avoid allocating a second copy for an activity-only save.
        if before.requester == row.requester
            && before.milestone == row.milestone
            && before.waiting_on == row.waiting_on
            && before.questions == row.questions
            && before.escalation == row.escalation
            && before.proposal == row.proposal
        {
            return;
        }
        Some(Facts::of(before))
    } else {
        None
    };
    changes.insert(row.number, Change { before, ended: None, amended: false }).expect("one baseline per saved task");
}

pub(crate) fn terminals(domain: &mut Domain, ready: bool, output_start: u32, out: &Queue<Request>) {
    if !ready {
        return;
    }
    let Some(changes) = &mut domain.work_changes else { return };
    for request in out.iter().skip(skein_lib::usize_of(output_start)) {
        if let Request::Save { record } = request {
            let (task, ended) = if let Stored::Ended(row) = record {
                (row.number, Some((row.requester, row.depth)))
            } else if let Stored::PersonProposal(proposal) | Stored::DecidedProposal(proposal) = record
                && let PersonAction::Amend { task, .. } = proposal.action
            {
                (task, None)
            } else {
                continue;
            };
            if let Some(change) = changes.get_mut(&task) {
                if ended.is_some() {
                    change.ended = ended;
                } else {
                    change.amended = true;
                }
            } else {
                changes
                    .insert(task, Change { before: None, ended, amended: ended.is_none() })
                    .expect("one baseline per saved task");
            }
        }
    }
}

impl Domain {
    /// Begin collecting changed work for one enclosing engine decision.
    pub fn begin_work_moves(&mut self) {
        assert!(self.work_changes.replace(Map::uncapped()).is_none(), "one enclosing work decision");
    }

    /// Drain the decision's work notices, once per task, holder and connector.
    pub fn finish_work_moves(&mut self) -> List<(u16, Ask)> {
        let changes = self.work_changes.take().expect("begun work decision");
        let mut notices = List::uncapped();
        for (&task, change) in &changes {
            let mut covered = Set::with_capacity(u32::MAX);
            let final_line = if let Some(row) = record(self, task) {
                if !change.amended
                    && change.ended.is_none()
                    && let Some(before) = &change.before
                    && before == &Facts::of(row)
                {
                    continue;
                }
                Some((row.requester, row.depth))
            } else {
                change.ended
            };
            if let Some((requester, depth)) = final_line {
                lineage(self, task, requester, depth, &mut covered, &mut notices);
            }
            if let Some(before) = &change.before
                && let Party::Task(parent) = before.requester
            {
                // A reparenting can also change the view of the old line.
                if let Some(row) = record(self, parent) {
                    lineage(self, task, before.requester, row.depth.saturating_add(1), &mut covered, &mut notices);
                }
            }
        }
        notices
    }
}

fn lineage(
    domain: &Domain,
    task: u64,
    mut requester: Party,
    depth: u32,
    covered: &mut Set<(u64, u16)>,
    out: &mut List<(u16, Ask)>,
) {
    let mut via = task;
    for _ in 0..depth {
        let Party::Task(holder) = requester else { return };
        let Some(row) = record(domain, holder) else { return };
        if row.holds_taken {
            for holding in &row.holdings {
                if let Holding::Write { resource, .. } = holding
                    && holds::claimed(domain, holding)
                    && covered.insert((holder, resource.connector)).expect("one entry per holding")
                {
                    out.push((resource.connector, Ask::HolderWorkMoved { holder, via, task }))
                        .expect("decision saves times depth and holdings");
                }
            }
        }
        requester = row.requester;
        via = holder;
    }
}
