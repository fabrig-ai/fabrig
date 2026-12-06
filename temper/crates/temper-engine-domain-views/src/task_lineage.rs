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
    pub work: u64,
    pub piece: bool,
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
            name: forge::ChangeFrom {
                task: task.chip.number,
                title: fit(task.chip.name.as_deref().unwrap_or(&task.chip.title.bytes)),
            },
            project: task.project,
            requester: task.requester,
            executor: task.executor,
            tracked: task.priority.is_some(),
            work: task.work,
            piece: is_piece(task.chip.number, task.work, task.recipes.is_some(), task.flags.conversation),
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

/// A recipe set's root is a piece unless it is a conversation.
pub(crate) const fn is_piece(task: u64, work: u64, has_recipes: bool, conversation: bool) -> bool {
    task == work && has_recipes && !conversation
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

/// The task named by a party's live answer.
#[must_use]
pub fn live_task(answer: &Answer) -> Option<&documents::Task> {
    let Answer::Document(document) = answer else { return None };
    let documents::Document::Task(row) = document.as_ref() else { return None };
    Some(row)
}

/// The task named by a party's answer, live or ended.
#[must_use]
pub fn task_document(answer: &Answer) -> Option<&documents::Task> {
    if let Answer::Ended(ended) = answer
        && let EndedValue::Task { document, .. } = &ended.value
    {
        return Some(document.as_ref());
    }
    live_task(answer)
}
