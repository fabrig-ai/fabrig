//! Jig's notifications, kept only in memory (jig/docs/design/domain/connectors-procedures.md, 1.8;
//! jig/docs/design/domain/connectors.md, 3.3; jig/docs/design/domain/engine/peers.md, 5.2).
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Phase, RunContext},
    resources::{Name, TaskHold, Writer},
};
use skein_lib::{List, Map, Set};

use super::Domain;

#[cfg(test)]
mod tests;

#[derive(Debug, Hash)]
struct Procedure {
    context: Box<RunContext>,
    offered: Option<(u16, u32, u64)>,
}

#[derive(Debug, Hash)]
struct Holder {
    context: Box<RunContext>,
    resources: Set<Name>,
}

#[derive(Debug, Hash)]
pub(super) struct Facts {
    procedures: Map<u64, Procedure>,
    // Only taken holds are exclusive. Several tasks may claim the same resource.
    pub(super) holders: Map<Name, u64>,
    holding_tasks: Map<u64, Holder>,
    standing_tasks: Map<(u32, u32), u64>,
    writers: Map<Name, (Writer, Option<u64>)>,
    task_holds: Map<u64, (u32, u64, TaskHold)>,
    sign_off_bounds: Map<u64, skein_lib::Wall>,
}

impl Facts {
    pub(super) fn new() -> Self {
        // Jig admits and bounds these live tasks, holds and slots.
        Self {
            procedures: Map::uncapped(),
            holders: Map::uncapped(),
            holding_tasks: Map::uncapped(),
            standing_tasks: Map::uncapped(),
            writers: Map::uncapped(),
            task_holds: Map::uncapped(),
            sign_off_bounds: Map::uncapped(),
        }
    }

    fn keep(&mut self, context: Box<RunContext>, offered: Option<(u16, u32, u64)>) {
        self.procedures.insert(context.task, Procedure { context, offered }).expect("one row per live procedure");
    }
}

impl Domain {
    /// Facts told with this task's own resource claim or hold.
    #[must_use]
    pub fn holding_context(&self, task: u64) -> Option<&RunContext> {
        Some(&self.task_facts.holding_tasks.get(&task)?.context)
    }

    /// Standing task links arriving with `Restored` and the hold notices, after the row exchange.
    pub fn add_standing_tasks(&self, tasks: &mut Set<u64>) {
        for (task, procedure) in &self.task_facts.procedures {
            tasks.insert(*task).expect("bounded live tasks");
            for ancestor in &procedure.context.lineage {
                tasks.insert(ancestor.task).expect("bounded live ancestors");
            }
            for delegate in &procedure.context.delegates {
                tasks.insert(delegate.task).expect("bounded live delegates");
            }
        }
        for (task, holder) in &self.task_facts.holding_tasks {
            tasks.insert(*task).expect("bounded live holders and claimants");
            for ancestor in &holder.context.lineage {
                tasks.insert(ancestor.task).expect("bounded live ancestors");
            }
        }
        for (_, (_, task)) in &self.task_facts.writers {
            if let Some(task) = task {
                tasks.insert(*task).expect("bounded live writers");
            }
        }
    }

    /// Latest task context from a lifecycle notification or offer, not a live read.
    #[must_use]
    pub fn procedure_context(&self, task: u64) -> Option<&RunContext> {
        Some(&self.task_facts.procedures.get(&task)?.context)
    }

    /// The latest facts told for a procedure, holder or claimant.
    #[must_use]
    pub fn task_context(&self, task: u64) -> Option<&RunContext> {
        if let Some(context) = self.procedure_context(task) {
            return Some(context);
        }
        self.holding_context(task)
    }

    /// The registered change's write request is kept only in the task spec.
    #[must_use]
    pub fn written_parameter(&self, task: u64) -> Option<&[u8]> {
        crate::routing::written_parameter(&self.task_context(task)?.spec.parameters)
    }

    /// Procedure snapshots in task number order.
    #[must_use]
    pub fn procedure_contexts(&self) -> List<&RunContext> {
        let mut contexts = List::with_capacity(self.task_facts.procedures.len());
        for (_, row) in &self.task_facts.procedures {
            contexts.push(row.context.as_ref()).expect("one per procedure");
        }
        contexts
    }

    /// The snapshots of tasks holding or claiming the connector's resources.
    #[must_use]
    pub fn holder_contexts(&self) -> List<&RunContext> {
        let mut contexts = List::with_capacity(self.task_facts.holding_tasks.len());
        for (_, holder) in &self.task_facts.holding_tasks {
            contexts.push(holder.context.as_ref()).expect("one per holder");
        }
        contexts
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
                self.task_facts.sign_off_bounds.remove(&context.task);
                return;
            }
        };
        self.task_facts.keep(context, offered);
    }

    /// Remember the approval bound from the procedure's admitted wait report.
    pub fn keep_procedure_waits(&mut self, task: u64, waits: &[jig_domain_contract::parts::Wait]) {
        use jig_domain_contract::{
            ops::{AtBound, WaitKind},
            parts::Bound,
        };
        for wait in waits {
            if wait.kind == WaitKind::SignOff
                && let Bound::At { at, then: AtBound::Overdue } = wait.bound
            {
                self.task_facts.sign_off_bounds.insert(task, at).expect("bounded live procedures");
                return;
            }
        }
        self.task_facts.sign_off_bounds.remove(&task);
    }

    #[must_use]
    pub fn sign_off_bound(&self, task: u64) -> Option<skein_lib::Wall> {
        self.task_facts.sign_off_bounds.get(&task).copied()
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

    /// The most recent standing hold sourced to the forge's account.
    #[must_use]
    pub fn task_hold(&self, task: u64) -> Option<&(u32, u64, TaskHold)> {
        self.task_facts.task_holds.get(&task)
    }

    /// Take a lifecycle notice, retiring only the named hold revision.
    pub fn task_hold_changed(&mut self, task: u64, project: u32, revision: u64, held: Option<TaskHold>) {
        if let Some(held) = held {
            self.task_facts.task_holds.insert(task, (project, revision, held)).expect("one hold per live task");
        } else if let Some((_, current, _)) = self.task_hold(task)
            && *current == revision
        {
            self.task_facts.task_holds.remove(&task);
        }
    }

    /// The task holding this forge resource. The forge declares only exclusive holds.
    #[must_use]
    pub fn resource_holder(&self, resource: &Name) -> Option<u64> {
        self.task_facts.holders.get(resource).copied()
    }

    /// The latest told context (including its task number) of the resource's holder, not a queued claimant.
    #[must_use]
    pub fn resource_holder_context(&self, resource: &Name) -> Option<&RunContext> {
        let task = self.resource_holder(resource)?;
        Some(&self.task_facts.holding_tasks.get(&task)?.context)
    }

    /// Latest context from a hold or claim notice for the task.
    #[must_use]
    pub fn holding_task_context(&self, task: u64) -> Option<&RunContext> {
        Some(&self.task_facts.holding_tasks.get(&task)?.context)
    }

    /// In task-number order, one context per task in `project` that holds or has claimed a copy or offer ref.
    /// A caller can use the requester and lineage in the context to count only copies belonging to a given person.
    #[must_use]
    pub fn copy_holders(&self, project: u32, name_bytes: u32) -> List<&RunContext> {
        let mut holders = List::uncapped();
        for (_, holder) in &self.task_facts.holding_tasks {
            if holder.context.project != project {
                continue;
            }
            for resource in &holder.resources {
                let Some(name) = crate::routing::forge_name(resource.connector, resource, name_bytes) else {
                    continue;
                };
                if super::copy_branch::is_copy(self, &name) {
                    holders.push(holder.context.as_ref()).expect("one row per live copy holder");
                    break;
                }
            }
        }
        holders
    }

    /// The latest standing task jig told the forge for this project and charter, if any.
    #[must_use]
    pub fn standing_task(&self, project: u32, charter: u32) -> Option<u64> {
        self.task_facts.standing_tasks.get(&(project, charter)).copied()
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

    /// Record a live or restored taking, promoting an existing claim if there is one.
    pub fn resource_taken(&mut self, resource: Name, context: Box<RunContext>) {
        self.task_facts.holders.insert(resource.clone(), context.task).expect("one row per exclusive hold");
        self.resource_claimed(resource, context);
    }

    /// Record a declared holding that has not been taken yet.
    pub fn resource_claimed(&mut self, resource: Name, context: Box<RunContext>) {
        let task = context.task;
        if let Some(row) = self.task_facts.holding_tasks.get_mut(&task) {
            row.resources.insert(resource).expect("one row per declared holding");
            row.context = context;
        } else {
            let mut resources = Set::with_capacity(u32::MAX);
            resources.insert(resource).expect("first declared holding");
            self.task_facts.holding_tasks.insert(task, Holder { context, resources }).expect("one row per live holder");
        }
    }

    /// Replace the snapshot for all known holdings and claims of the moved member.
    pub fn holder_recipes_moved(&mut self, context: Box<RunContext>) {
        if let Some(row) = self.task_facts.holding_tasks.get_mut(&context.task) {
            row.context = context;
        }
    }

    /// Retire the named hold or claim without disturbing another task on the same resource.
    pub fn resource_released(&mut self, resource: &Name, task: u64) {
        if self.resource_holder(resource) == Some(task) {
            self.task_facts.holders.remove(resource);
        }
        if let Some(row) = self.task_facts.holding_tasks.get_mut(&task) {
            row.resources.remove(resource);
            if row.resources.is_empty() {
                self.task_facts.holding_tasks.remove(&task);
            }
        }
    }

    /// Apply a standing-task notice, including a cleared selection.
    pub fn remember_standing_task(&mut self, project: u32, charter: u32, task: Option<u64>) {
        let key = (project, charter);
        if let Some(task) = task {
            self.task_facts.standing_tasks.insert(key, task).expect("one standing task per project charter");
        } else {
            self.task_facts.standing_tasks.remove(&key);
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
