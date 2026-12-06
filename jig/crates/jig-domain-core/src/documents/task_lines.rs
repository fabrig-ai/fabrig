//! The shared task line, constructed from a live or loaded ended owner row.

use crate::{
    Core, Limits,
    documents::{Count, Missing, PhaseCounts, WaitsOn},
};
use jig_domain_contract::recipes::WorkRecipes;
pub use jig_domain_core_vocabulary::documents::task_lines::*;
use jig_domain_tasks as tasks;
use skein_lib::List;

fn role(core: &Core, party: u64, project: u32) -> Result<(), Missing> {
    if core.people.role(party, project).is_none() {
        return Err(Missing::NotAllowed);
    }
    Ok(())
}

/// While the work lives its recipes take precedence over the names kept at the root's end.
pub(super) fn work_recipes(core: &Core, number: u64, work: u64, kept: Option<&WorkRecipes>) -> Option<WorkRecipes> {
    if work == 0 || work != number {
        return None;
    }
    match core.work(work) {
        Some(recipes) => Some(recipes.names()),
        None => kept.cloned(),
    }
}

/// A shrunk task has a line, but no conversation read or live subtree
/// (protocol/store/retention.md, 7).
pub fn task_line_from_summary(
    core: &Core,
    limits: &Limits,
    party: u64,
    summary: &tasks::TaskSummary,
) -> Result<TaskLine, Missing> {
    role(core, party, summary.project)?;
    Ok(TaskLine {
        parts: List::with_capacity(0),
        chip: super::chip_from_summary(limits, summary),
        project: summary.project,
        requester: summary.requester,
        tracked: summary.tracked,
        label: summary.label,
        flags: summary.flags,
        changed: summary.changed,
        last_activity: summary.last_activity,
        ended_at: Some(summary.ended_at),
        budget: super::task_tree::budget_figures(summary.numbers, summary.funder, summary.deadline),
        waits_on: WaitsOn::Nothing,
        wait: None,
        nearest: None,
        phases: PhaseCounts::ZERO,
        delegates_done: summary.ended_delegates.done,
        delegates_total: summary.ended_delegates.done.saturating_add(summary.ended_delegates.failed),
        closer: summary.is_closer(),
        ordinary_delegates: summary.ordinary_delegates(),
        held_below: 0,
        conversation: None,
        summary_only: true,
        work: summary.work,
        recipe: summary.recipe.clone(),
        recipes: work_recipes(core, summary.number, summary.work, summary.kept_recipes.as_ref()),
    })
}

/// Construct a visible task's line without retaining derived facts.
pub fn task_line(
    core: &Core,
    limits: &Limits,
    party: u64,
    row: &tasks::TaskRecord,
    ended_read: Option<u64>,
) -> Result<TaskLine, Missing> {
    role(core, party, row.project)?;
    let projection = crate::runs::waits::read(core, limits, row);
    let phases = projection.phases;
    let ended = match row.phase {
        tasks::Phase::Ended(_) => true,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } | tasks::Phase::Closing(_) => false,
    };
    let held_below = phases.held.saturating_sub(match row.phase {
        tasks::Phase::Held { .. } => 1,
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => 0,
    });
    let conversation = match row.requester {
        tasks::Party::Person(requester) if row.flags.conversation => {
            let seen = if ended { ended_read } else { core.people.conversation_seen(requester, row.number) }
                .ok_or(Missing::Unknown)?;
            let unread = row.last_reply().saturating_sub(seen);
            let count = u32::try_from(unread.min(u64::from(limits.people.inbox_entries))).expect("bounded unread");
            Some(ConversationRead {
                seen,
                unread: if unread > u64::from(limits.people.inbox_entries) {
                    Count::AtLeast(count)
                } else {
                    Count::Known(count)
                },
            })
        }
        tasks::Party::Person(_) | tasks::Party::Task(_) | tasks::Party::Deployment { .. } => None,
    };
    Ok(TaskLine {
        parts: List::with_capacity(0),
        chip: super::small::chip_with_core(core, limits, party, row)?,
        project: row.project,
        requester: row.requester,
        tracked: row.tracked,
        label: row.label,
        flags: row.flags,
        changed: row.changed,
        last_activity: row.last_activity,
        ended_at: row.ended_at,
        budget: super::task_tree::budget(row),
        waits_on: projection.on,
        wait: projection.waits.first,
        nearest: projection.waits.nearest,
        phases,
        delegates_done: row.ended_delegates.done,
        delegates_total: core
            .tasks
            .live_delegate_count(row)
            .saturating_add(row.ended_delegates.done)
            .saturating_add(row.ended_delegates.failed),
        closer: row.is_closer(),
        ordinary_delegates: core.tasks.ordinary_delegates(row),
        held_below,
        conversation,
        summary_only: false,
        work: row.work,
        recipe: row.recipe.clone(),
        recipes: work_recipes(core, row.number, row.work, row.kept_recipes.as_deref()),
    })
}
