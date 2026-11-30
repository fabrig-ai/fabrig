//! Jig's notifications, kept only in memory (jig/docs/design/domain/connectors-procedures.md, 1.8;
//! jig/docs/design/domain/connectors.md, 3.3).
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Phase, RunContext},
    resources::{Name, Writer},
};
use skein_lib::Map;

use super::Domain;

#[derive(Debug, Hash)]
struct Procedure {
    context: Box<RunContext>,
    offered: Option<(u16, u32, u64)>,
}

#[derive(Debug, Hash)]
pub(super) struct Facts {
    procedures: Map<u64, Procedure>,
    pub(super) holders: Map<Name, u64>,
    writers: Map<Name, (Writer, Option<u64>)>,
}

impl Facts {
    pub(super) fn new() -> Self {
        // The core admits and bounds these live tasks, holds and slots.
        Self { procedures: Map::uncapped(), holders: Map::uncapped(), writers: Map::uncapped() }
    }

    fn keep(&mut self, context: Box<RunContext>, offered: Option<(u16, u32, u64)>) {
        self.procedures.insert(context.task, Procedure { context, offered }).expect("one row per live procedure");
    }
}

impl Domain {
    /// Latest task context from a lifecycle notification or offer, not a live read.
    #[must_use]
    pub fn procedure_context(&self, task: u64) -> Option<&RunContext> {
        Some(&self.task_facts.procedures.get(&task)?.context)
    }

    /// The connector, code and fence of the outstanding `Start`, if any.
    #[must_use]
    pub fn offered_step(&self, task: u64) -> Option<(u16, u32, u64)> {
        self.task_facts.procedures.get(&task)?.offered
    }

    /// A step can be outstanding even when its offered inbox is empty.
    #[must_use]
    pub fn procedure_pending(&self, task: u64) -> bool {
        self.offered_step(task).is_some()
    }

    /// Keep a lifecycle snapshot, retiring the offer when a task is kept or closes.
    pub fn keep_procedure_context(&mut self, context: Box<RunContext>) {
        let offered = match context.phase {
            Phase::Waiting | Phase::Active(_) => self.offered_step(context.task),
            Phase::Held { .. } | Phase::Closing(_) => None,
            Phase::Ended(_) => {
                self.task_facts.procedures.remove(&context.task);
                return;
            }
        };
        self.task_facts.keep(context, offered);
    }

    /// Keep the context and fence of a `Start` notification together.
    pub fn offer_procedure_step(&mut self, connector: u16, code: u32, step: u64, context: Box<RunContext>) {
        self.task_facts.keep(context, Some((connector, code, step)));
    }

    /// Out-of-date answers do not retire a newer outstanding offer.
    pub fn answer_procedure_step(&mut self, task: u64, step: u64) {
        if let Some(row) = self.task_facts.procedures.get_mut(&task)
            && let Some((_, _, offered)) = row.offered
            && offered == step
        {
            row.offered = None;
        }
    }

    /// The task holding this forge resource. The forge declares only exclusive holds.
    #[must_use]
    pub fn resource_holder(&self, resource: &Name) -> Option<u64> {
        self.task_facts.holders.get(resource).copied()
    }

    /// The writer occupying the slot, and its task if known. Restored effects
    /// are identified by entry; the forge can look up the task in its outbox.
    #[must_use]
    pub fn writer_slot(&self, resource: &Name) -> Option<(Writer, Option<u64>)> {
        let &(writer, task) = self.task_facts.writers.get(resource)?;
        let task = match writer {
            Writer::Effect { entry } if task.is_none() => match self.entries.get(&entry) {
                Some(row) => Some(row.entry.task),
                None => None,
            },
            Writer::Effect { .. } | Writer::Run { .. } => task,
        };
        Some((writer, task))
    }

    /// Record a live or restored taking.
    pub fn resource_taken(&mut self, resource: Name, task: u64) {
        self.task_facts.holders.insert(resource, task).expect("one row per exclusive hold");
    }

    /// Retire the named hold, not a subsequent holder's.
    pub fn resource_released(&mut self, resource: &Name, task: u64) {
        if self.resource_holder(resource) == Some(task) {
            self.task_facts.holders.remove(resource);
        }
    }

    /// Record a live or restored writer slot.
    pub fn writer_taken(&mut self, resource: Name, writer: Writer, task: Option<u64>) {
        self.task_facts.writers.insert(resource, (writer, task)).expect("one writer slot per resource");
    }

    /// Free only the named writer; the freeing may know more about the task than the taking did.
    pub fn writer_freed(&mut self, resource: &Name, writer: Writer) {
        if let Some(&(current, _)) = self.task_facts.writers.get(resource)
            && current == writer
        {
            self.task_facts.writers.remove(resource);
        }
    }
}
