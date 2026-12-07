//! What a holder asked above about a question (jig/docs/design/domain/tasks/deferrals.md, 6.2).

use crate::deferrals::holding_slot;
use crate::domain::{Domain, record};
use crate::{AskedAbove, DeferUntil, Executor, HoldingState, Party, QuestionCredit};
use skein_lib::Wall;

pub(crate) fn deferred_to(domain: &Domain, holder: u64, until: DeferUntil) -> Option<AskedAbove> {
    match until {
        DeferUntil::Answer { question } => Some(AskedAbove::Question(question)),
        DeferUntil::Task { task } => {
            let row = record(domain, task)?;
            if row.requester != Party::Task(holder) {
                return None;
            }
            match row.executor() {
                Executor::Person(_) => Some(AskedAbove::Task(task)),
                Executor::Agent { .. } | Executor::Job { .. } | Executor::Procedure { .. } => None,
            }
        }
        DeferUntil::At { .. } => None,
    }
}

impl Domain {
    /// Keep a link on the current holding. The act has admitted its target.
    pub fn link_question(&mut self, holder: u64, asker: u64, question: u64, to: AskedAbove) {
        let Some((place, owner)) = holding_slot(self, holder, asker, question) else { return };
        let state = place.get_or_insert(HoldingState::EMPTY);
        if state.escalated != Some(to) {
            state.escalated = Some(to);
            changed(self, asker, owner);
        }
    }

    /// Clear a link; count anew only if the question stays open at this holding.
    pub fn clear_question_link(&mut self, holder: u64, asker: u64, question: u64, recount: Option<Wall>) {
        let Some((place, owner)) = holding_slot(self, holder, asker, question) else { return };
        let Some(state) = place.as_mut() else { return };
        if state.escalated.is_some() || (recount.is_none() && state.recount.is_some()) {
            state.escalated = None;
            state.recount = recount;
            changed(self, asker, owner);
        }
    }

    /// A link is separate from its deferral and its watch. Check the named live record instead.
    #[must_use]
    pub fn has_stale_question_links(&self, asker: u64) -> bool {
        let Some(row) = record(self, asker) else { return false };
        for credit in &row.questions {
            if stale_holder(self, asker, credit).is_some() {
                return true;
            }
        }
        false
    }
}

fn changed(domain: &mut Domain, asker: u64, owner: u64) {
    crate::questions::changed(domain, owner);
    // The alarm is the asker's even when the holding is stored on the holder.
    crate::questions::changed(domain, asker);
}

pub(crate) fn ended(domain: &mut Domain, holder: u64, target: AskedAbove, at: Wall) {
    for question in &domain.held_questions(holder) {
        if let Some(state) = domain.question_holding(question.asker, question.number)
            && state.escalated == Some(target)
        {
            domain.clear_question_link(holder, question.asker, question.number, Some(at));
        }
    }
}

pub(crate) fn task_ended(domain: &mut Domain, task: u64, at: Wall) {
    let row = record(domain, task).expect("ending task still indexed");
    match row.executor() {
        Executor::Person(_) => {}
        Executor::Agent { .. } | Executor::Job { .. } | Executor::Procedure { .. } => return,
    }
    let target = AskedAbove::Task(task);
    match row.requester {
        Party::Task(holder) => ended(domain, holder, target, at),
        Party::Person(_) | Party::Deployment { .. } => {
            // A move to a person keeps a reference to the task that made it.
            let references = row.references.clone();
            for holder in references {
                ended(domain, holder, target, at);
            }
        }
    }
}

fn stale_holder(domain: &Domain, asker: u64, credit: &QuestionCredit) -> Option<u64> {
    let holder = credit.ticket(asker).current_task()?;
    let target = crate::deferrals::current_holding(domain, asker, credit)?.escalated?;
    let live = match target {
        AskedAbove::Question(question) => crate::deferrals::credit(domain, holder, question).is_some(),
        AskedAbove::Task(task) => record(domain, task).is_some(),
    };
    if live { None } else { Some(holder) }
}

pub(crate) fn recheck(domain: &mut Domain, asker: u64, wall: Wall) {
    let Some(row) = record(domain, asker) else { return };
    let mut stale = skein_lib::List::uncapped();
    for credit in &row.questions {
        if let Some(holder) = stale_holder(domain, asker, credit) {
            stale.push((holder, credit.number)).expect("one link per open credit");
        }
    }
    for &(holder, question) in &stale {
        domain.clear_question_link(holder, asker, question, Some(wall));
    }
}
