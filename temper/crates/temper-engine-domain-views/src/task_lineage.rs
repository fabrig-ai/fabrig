//! The compact task facts a page keeps from a party's answer (jig/docs/design/domain/engine/peers.md, 1).
use alloc::boxed::Box;
use jig_domain_core::{
    documents,
    reads::{Answer, EndedValue},
};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Map, Wall};
use temper_engine_domain_forge as forge;

#[derive(Clone, Debug, Hash)]
pub struct TaskRow {
    pub name: forge::ChangeFrom,
    pub project: u32,
    pub requester: tasks::Party,
    pub executor: tasks::Executor,
    pub tracked: bool,
    pub ended: Option<forge::DecidedEnd>,
}

impl TaskRow {
    #[must_use]
    pub fn from_answer(answer: Answer) -> Option<Self> {
        let (task, ended) = if let Answer::Document(document) = answer {
            let documents::Document::Task(task) = *document else { return None };
            (task, None)
        } else if let Answer::Ended(ended) = answer {
            let EndedValue::Task { document, result } = ended.value else { return None };
            let done = match result.ending {
                documents::Ending::Done(_) => true,
                documents::Ending::Failed(_) | documents::Ending::Cancelled { .. } => false,
            };
            (document, Some(forge::DecidedEnd { at: ended.at?, done }))
        } else {
            return None;
        };
        Some(Self {
            name: forge::ChangeFrom { task: task.chip.number, title: fit(&task.chip.title.bytes) },
            project: task.project,
            requester: task.requester,
            executor: task.executor,
            tracked: task.priority.is_some(),
            ended,
        })
    }

    #[must_use]
    pub const fn parent(&self) -> Option<u64> {
        if let tasks::Party::Task(parent) = self.requester { Some(parent) } else { None }
    }

    #[must_use]
    pub const fn ended_at(&self) -> Option<Wall> {
        if let Some(end) = &self.ended { Some(end.at) } else { None }
    }
}

pub(crate) fn fit(bytes: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(bytes, 256))
}

/// The nearest-parent-first walk through a party's answers, ending at a project boundary.
pub(crate) fn next(rows: &Map<u64, TaskRow>, project: u32, parent: u64) -> Option<&TaskRow> {
    let row = rows.get(&parent)?;
    if row.project != project {
        return None;
    }
    Some(row)
}

/// The outermost tracked goal, excluding a gathering task (temper/docs/design/client/forge/README.md, 4.1).
#[must_use]
pub fn public_goal(core: &Core, task: u64) -> Option<u64> {
    let mut current = core.tasks.task(task)?;
    let mut goal = None;
    for _ in 0..=current.depth {
        if current.tracked.is_some() && !tasks::gathering::executor(current.executor) {
            goal = Some(current.number);
        }
        match current.requester {
            tasks::Party::Task(parent) => current = core.tasks.task(parent)?,
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => return goal,
        }
    }
    None
}
