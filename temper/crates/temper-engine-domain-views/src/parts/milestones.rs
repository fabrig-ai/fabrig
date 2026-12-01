//! Compose milestone totals and the ask's goal lines (temper/docs/design/client/forge/parts.md, 3).
use super::{Making, Memory, TaskFacts, TaskLine, encode, encoded, forge, note_load, nothing, tasks, unreadable};
use jig_domain_contract::parts::DELEGATE_LINES;
use skein_lib::List;

#[expect(clippy::manual_map, reason = "step code matches the optional headline without callbacks")]
pub(super) fn milestone(memory: &mut Memory, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> Making {
    if !tasks::gathering::executor(facts.executor) {
        return nothing();
    }
    let task = row.chip.number;
    let Some(totals) = crate::milestones::read(forge, row.project, task, row.ended_at, facts) else {
        return unreadable();
    };
    let delegates = facts.delegates.iter().take(DELEGATE_LINES);
    if delegates.len() != skein_lib::usize_of(facts.delegate_lines.len()) {
        return unreadable();
    }
    let mut goals = List::with_capacity(facts.delegate_lines.len());
    for (delegate, line) in delegates.zip(&facts.delegate_lines) {
        if delegate.number != line.chip.number {
            return unreadable();
        }
        let Some(notes) = &memory.entry(row.project, line.chip.number).notes else {
            return note_load(memory, row.project, line.chip.number);
        };
        let headline = match &notes.report {
            Some((headline, _)) => Some(headline.clone()),
            None => None,
        };
        goals.push((line.clone(), headline)).expect("the delegate prefix fits");
    }
    let mut oldest_failed = None;
    for goal in &facts.delegates {
        if goal.status == Some(tasks::Status::Failed)
            && let Some(at) = goal.ended_at
            && (oldest_failed.is_none() || Some((at, goal.number)) < oldest_failed)
        {
            oldest_failed = Some((at, goal.number));
        }
    }
    let attention = super::attention::milestone(forge, row, facts, oldest_failed, &totals);
    encoded(encode::milestone(facts.concluded_at, &totals, goals.as_slice(), attention))
}
