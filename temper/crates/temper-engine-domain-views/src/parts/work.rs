//! Folded way-root facts from memory (temper/docs/design/client/forge/parts.md, 3–4).
use super::{Making, TaskFacts, TaskLine, attention, encode, encoded, forge, milestones, nothing, tasks};
use jig_domain_contract::parts::PhaseLine;
use temper_client_protocol_wire::v1::WorkPart;

pub(super) fn make(forge: &forge::Domain, row: &TaskLine, facts: &TaskFacts) -> Making {
    let task = row.chip.number;
    if row.chip.phase == PhaseLine::Ended || facts.root.is_none() || !is_piece(row) {
        return nothing();
    }
    let gathering = tasks::gathering::executor(facts.executor);
    let reds_owed =
        if gathering { forge.reds_owed(row.project, task) } else { forge.goal_reds_owed(row.project, task) };
    let (live_tasks, waiting_tasks) = milestones::direct_live(forge, facts, facts.live_delegates, gathering);
    encoded(encode::work(&WorkPart {
        attention: attention::work(forge, row, facts, gathering, reds_owed),
        reds_owed,
        closing: forge.goal_closing(task),
        live_tasks,
        waiting_tasks: waiting_tasks.unwrap_or(0),
        source_chat: facts.work_origin_title.clone(),
    }))
}

/// The work root need not be the root of its requester tree.
const fn is_piece(row: &TaskLine) -> bool {
    crate::task_lineage::is_piece(row.chip.number, row.work, row.recipes.is_some(), row.flags.conversation)
}

#[cfg(test)]
mod tests;
