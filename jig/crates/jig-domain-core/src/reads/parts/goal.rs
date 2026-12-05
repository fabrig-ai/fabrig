//! Live goal joins and the part watches that read them (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::Core;
use jig_domain_contract::parts::{LiveGoal, TaskFacts};
use jig_domain_tasks as tasks;
use skein_lib::{List, Map};

pub(super) fn is_goal(tracked: Option<u32>, executor: tasks::Executor) -> bool {
    tracked.is_some() && !tasks::gathering::executor(executor)
}

pub(super) fn read(core: &Core, project: u32, number: u64) -> Option<LiveGoal> {
    let row = core.tasks.task(number)?;
    if row.project != project || row.ended_at.is_some() || !is_goal(row.tracked, row.executor()) {
        return None;
    }
    let closer = match row.closer {
        Some(number) => match core.tasks.task(number) {
            Some(closer) if closer.project == project && closer.ended_at.is_none() => Some(number),
            Some(_) | None => None,
        },
        None => None,
    };
    Some(LiveGoal { task: number, hold: super::facts::hold(row), closer })
}

pub(crate) type Inputs = Map<u64, Option<LiveGoal>>;

pub(super) fn watch_inputs(rows: &List<TaskFacts>) -> Inputs {
    let mut inputs = Map::uncapped();
    for row in rows {
        if row.goal == Some(row.task) {
            continue;
        }
        // Saves of the row and its subtree already mark the watch. An ancestor
        // above the row can supply the goal or become a nearer one by tracking.
        for parent in &row.requester_chain {
            let is_goal = is_goal(parent.tracked, parent.executor);
            if parent.ended_at.is_none() && !tasks::gathering::executor(parent.executor) {
                let before = if is_goal { row.live_goal } else { None };
                let _previous = inputs.insert(parent.number, before).expect("bounded by visible row ancestry");
            }
            if is_goal {
                break;
            }
        }
    }
    inputs
}

pub(crate) fn changed(core: &Core, inputs: &Inputs, row: &tasks::TaskRecord) -> bool {
    // The tasks child publishes the goal when its closer is made or ends.
    match inputs.get(&row.number) {
        Some(before) => *before != read(core, row.project, row.number),
        None => false,
    }
}
