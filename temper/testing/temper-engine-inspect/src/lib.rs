//! The engine's frozen waits and bounded tables (temper/docs/design/testing/engine-checks.md, 2).
mod landings;
mod tables;
mod waits;

use jig_domain_core::test_access;
pub use tables::check_room_census;

use jig_domain_tasks as tasks;
use skein_lib::Time;
use skein_world::inspect::{Inspection, Wake};
use temper_engine_domain::Domain;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_landing::Phase;

/// Every documented landing wait, change step and making wait, in their design's words.
pub const KINDS: &[&str] = &[
    "landing: release",
    "landing: ready",
    "landing: turn",
    "landing: prepare",
    "landing: prefixes",
    "landing: open",
    "landing: close",
    "landing: delete",
    "landing: post",
    "landing: run",
    "landing: receipt",
    "landing: judgement",
    "landing: merge",
    "landing: record",
    "landing: ancestry",
    "landing: read",
    "landing: room",
    "change: producing",
    "change: opening",
    "change: checking",
    "change: gating",
    "change: queued",
    "change: first",
    "change: landing",
    "change: ready",
    "change: preparing",
    "change: judging",
    "change: updating",
    "change: resolving",
    "change: repairing",
    "change: waiting for copy repair",
    "change: cancelling gates",
    "change: held",
    "change: room",
    "making: room",
];

/// The root's forge waits and tables, using its task arena for ownership and prepare jobs.
pub fn inspect(root: &Domain, into: &mut Inspection) {
    let view = View::new(root.forge(), Some(root));
    landings::inspect(&view, into, |task| test_access::core(root.test_engine()).tasks.procedure_due(task).is_some());
    waits::inspect(&view, into);
    tables::inspect(&view, into);
}

/// The forge component alone, as driven by the forge world.
pub fn forge(forge: &forge::Domain, into: &mut Inspection) {
    forge_with_due(forge, into, |_| false);
}

/// Include wakes already delivered to the forge world's scripted root.
pub fn forge_with_due(forge: &forge::Domain, into: &mut Inspection, due: impl Fn(u64) -> bool) {
    let view = View::new(forge, None);
    landings::inspect(&view, into, due);
    waits::inspect(&view, into);
    tables::inspect(&view, into);
}

struct View<'a> {
    forge: &'a forge::Domain,
    root: Option<&'a Domain>,
    calls: Vec<Call>,
    read_retries: Vec<(u64, Time)>,
}

struct Call {
    number: u64,
    task: Option<u64>,
    read: Option<skein_lib::Token>,
    answered: bool,
}

impl<'a> View<'a> {
    fn new(forge: &'a forge::Domain, root: Option<&'a Domain>) -> Self {
        use skein_forge_client::CallOwner;
        let mut facts = forge.inspection_client().inspection_call_facts();
        facts.sort_unstable_by_key(|(number, _, _)| *number);
        let calls = facts
            .iter()
            .map(|&(number, owner, answered)| {
                let task = match owner {
                    CallOwner::Read(owner) => {
                        forge.inspection_read_task(*owner).or_else(|| forge.inspection_brief_task(*owner))
                    }
                    CallOwner::Entry(entry) => forge.inspection_entry(*entry).map(|entry| entry.task),
                    CallOwner::Resource(_) | CallOwner::Repository(_) => None,
                };
                let read = if let CallOwner::Read(owner) = owner { Some(*owner) } else { None };
                Call { number, task, read, answered }
            })
            .collect();
        // The retry readers belong to this frozen snapshot, not to an individual wait.
        let read_retries = forge
            .inspection_retry_readers()
            .iter()
            .filter_map(|&owner| Some((forge.inspection_read_task(owner)?, forge.inspection_read_retry(owner)?)))
            .collect();
        Self { forge, root, calls, read_retries }
    }

    fn ended(&self, task: u64) -> bool {
        if let Some(root) = self.root {
            return test_access::core(root.test_engine())
                .tasks
                .task(task)
                .is_none_or(|row| matches!(row.phase, tasks::Phase::Ended(_)));
        }
        if let Some(row) = self.forge.landing(task) {
            return landing_ended(&row.landing.phase);
        }
        self.forge.change(task).is_some_and(|row| matches!(row.change.state, State::Ended))
    }

    fn waiter(&self, task: u64) -> Wake {
        if self.ended(task) { Wake::Ended(task_name(task)) } else { Wake::Waiter(task_name(task)) }
    }

    fn landing_job(&self, task: u64, kind: u32) -> Option<Wake> {
        let root = self.root?;
        let core = test_access::core(root.test_engine());
        let owner = core.tasks.task(task)?;
        for child in owner.delegates.iter().rev() {
            if let Some(child) = core.tasks.task(*child)
                && child.executor() == (tasks::Executor::Job { kind })
                && !matches!(child.phase, tasks::Phase::Ended(_))
            {
                return Some(Wake::Waiter(task_name(child.number)));
            }
        }
        None
    }

    fn prepare(&self, row: &forge::LandingRow) -> Vec<Wake> {
        if let Some(wake) = self.landing_job(row.landing.task, forge::PREPARE_KIND) {
            return vec![wake];
        }
        // Preparing persists while the answered round opens its pull or retires
        // a stale prefix. The outstanding write, not the ended job, wakes it.
        let writes: Vec<_> = row
            .entries
            .iter()
            .filter(|entry| {
                entry.preparation == Some(row.landing.preparation) && self.forge.inspection_entry(entry.entry).is_some()
            })
            .map(|entry| Wake::Party(format!("forge: entry {}", entry.entry)))
            .collect();
        if !writes.is_empty() {
            return writes;
        }
        if self.root.is_none() && row.job.as_ref().is_none_or(|job| job.step.outcome.is_none()) {
            return vec![Wake::Party("prepare job".into())];
        }
        vec![Wake::Ended("prepare job".into())]
    }

    fn read_wakes(&self, task: u64) -> Vec<Wake> {
        let mut wakes = Vec::new();
        for call in &self.calls {
            if let Some(owner) = call.read
                && !call.answered
                && (call.task == Some(task) || self.forge.inspection_shared_read(owner, task))
            {
                wakes.push(Wake::Party(format!("forge: call {}", call.number)));
            }
        }
        // A gather refused client admission retains its read-line timer even
        // after its merge write ended and before another call is admitted.
        if self.root.is_none_or(|root| test_access::core(root.test_engine()).tasks.procedure_due(task).is_some())
            && let Some(at) = self.forge.inspection_landing_read_retry(task)
        {
            wakes.push(Wake::Timer(at));
        }
        // Restart freshness is owned by the client's resource reader, not a
        // change's read token (domain/forge/catching-up.md, 2 and 4).
        for resource in self.forge.inspection_restart_reads(task) {
            wakes.push(Wake::Party(format!(
                "forge: restart read {}/{}/{:?}",
                resource.repository.forge, resource.repository.repository, resource.what
            )));
        }
        for &(reader, at) in &self.read_retries {
            if reader == task {
                wakes.push(Wake::Timer(at));
            }
        }
        wakes
    }

    fn answerer(&self, task: u64) -> Wake {
        if let Some(root) = self.root
            && let Some(row) = test_access::core(root.test_engine()).tasks.task(task)
            && let tasks::Party::Task(requester) = row.requester
        {
            return self.waiter(requester);
        }
        Wake::Party("person".into())
    }
}

fn task_name(task: u64) -> String {
    format!("task {task}")
}

fn landing_ended(phase: &Phase) -> bool {
    matches!(phase, Phase::Landed | Phase::Cancelled)
}
