//! Compose milestone totals, whole-live-goal facts and goal lines (temper/docs/design/client/forge/parts.md, 3).
use super::{Making, Memory, TaskFacts, TaskLine, encode, encoded, forge, note_load, nothing, tasks, unreadable};
use jig_domain_contract::parts::{DELEGATE_LINES, TaskHold};
use skein_lib::List;
use temper_client_protocol_wire::v1::{GoalClosing, MilestoneLiveGoals};

#[cfg(test)]
pub(super) mod tests;

#[expect(clippy::manual_map, reason = "step code matches the optional headline without callbacks")]
pub(super) fn milestone(memory: &mut Memory, forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> Making {
    if !tasks::gathering::executor(facts.executor) {
        return nothing();
    }
    let task = row.chip.number;
    let Some(totals) = crate::milestones::read(forge, row.project, task, row.ended_at, facts) else {
        return unreadable();
    };
    let (live_goals, waiting_goals) = direct_live(forge, facts, totals.live, true);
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
    encoded(encode::milestone(facts.concluded_at, &totals, goals.as_slice(), attention, live_goals, waiting_goals))
}

/// A gathering counts only its party delegates and can report a common state.
pub(super) fn direct_live(
    forge: &forge::Domain,
    facts: &TaskFacts,
    live: u32,
    gathering: bool,
) -> (Option<MilestoneLiveGoals>, Option<u32>) {
    if live == 0 {
        return (None, Some(0));
    }
    let mut count = 0_u32;
    let mut waiting_count = 0_u32;
    let mut landing = gathering;
    let mut waiting = gathering;
    for goal in &facts.delegates {
        if (gathering && goal.application_delegate) || goal.ended_at.is_some() || goal.status.is_some() {
            continue;
        }
        count = count.checked_add(1).expect("bounded direct delegates");
        waiting_count = waiting_count.checked_add(u32::from(goal.waiting)).expect("bounded direct delegates");
        landing = landing && forge.goal_closing(goal.number) == GoalClosing::Landing;
        waiting = waiting
            && match goal.hold {
                Some(TaskHold { why: tasks::Hold::Placed { .. }, .. }) => true,
                Some(_) => false,
                None => goal.waiting,
            };
    }
    if count != live {
        return (None, None);
    }
    let common = if landing {
        Some(MilestoneLiveGoals::Landing)
    } else if waiting {
        Some(MilestoneLiveGoals::Waiting)
    } else {
        None
    };
    (common, Some(waiting_count))
}
