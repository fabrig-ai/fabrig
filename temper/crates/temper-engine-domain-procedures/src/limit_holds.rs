//! Limit wait observations, ordered releases and their in-flight marks.
use alloc::boxed::Box;
use jig_domain_contract::resources::HoldFence;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Map, Queue};
use temper_engine_domain_boundary::routing::Work;
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
/// Only the account is durable; observations and queued releases belong to this process.
#[derive(Hash, Debug)]
struct Waiting {
    row: forge::LimitHold,
    observed: Option<u64>,
    queued: bool,
}

#[derive(Hash, Debug)]
pub struct Holds {
    waiting: Map<u64, Waiting>,
}
impl Holds {
    #[must_use]
    pub fn new(capacity: u32) -> Self {
        Self { waiting: Map::with_capacity(capacity) }
    }
    /// Kept limit holds, oldest first, for the deployment's Needs-you read.
    #[must_use]
    pub fn rows(&self) -> Box<[forge::LimitHold]> {
        let mut ordered = Map::with_capacity(self.waiting.len());
        for (_, waiting) in &self.waiting {
            let row = &waiting.row;
            ordered.insert((row.order, row.task), row.task).expect("one limit hold per task");
        }
        let mut rows = List::with_capacity(ordered.len());
        for (_, task) in &ordered {
            rows.push(self.waiting.get(task).expect("ordered held task").row.clone()).expect("counted holds");
        }
        rows.into_boxed()
    }

    /// The retained limit account only while its exact task hold still stands.
    /// Inspection uses the same ownership test as release (testing/engine-checks.md, 2.2).
    #[must_use]
    pub fn inspect(&self, forge: &forge::Domain, task: u64) -> Option<&forge::LimitHold> {
        let waiting = self.waiting.get(&task)?;
        if current(forge, &waiting.row) { Some(&waiting.row) } else { None }
    }

    /// End every wait on a raised setting; otherwise give freed room oldest first.
    /// Each queued release checks the exact hold revision before going through jig's control path.
    pub fn end(&mut self, forge: &forge::Domain, work: &mut Queue<Work>, member: &[u8], configured: u64) {
        let mut rooms = Map::with_capacity(self.waiting.len());
        for row in self.rows() {
            if row.member.as_ref() != member {
                continue;
            }
            if !current(forge, &row) {
                queue(self, work, &row);
                continue;
            }
            if configured > row.configured {
                queue(self, work, &row);
                continue;
            }
            let counted = forge.limit_usage(&row.set);
            let available = match rooms.get(&row.set) {
                Some(available) => *available,
                None => match counted {
                    Some(used) => configured.saturating_sub(used),
                    None => configured,
                },
            };
            if self.waiting.get(&row.task).expect("kept hold").queued {
                if counted.is_some() {
                    rooms.insert(row.set.clone(), available.saturating_sub(row.room)).expect("one set per held task");
                }
                continue;
            }
            if row.room > available {
                continue;
            }
            if counted.is_some() {
                rooms
                    .insert(row.set.clone(), available.checked_sub(row.room).expect("selected hold fits"))
                    .expect("one set per held task");
            }
            queue(self, work, &row);
        }
    }
}

fn queue(holds: &mut Holds, work: &mut Queue<Work>, row: &forge::LimitHold) {
    let waiting = holds.waiting.get_mut(&row.task).expect("kept hold");
    if !waiting.queued {
        waiting.queued = true;
        work.push(Work::ForgeLimitRelease { task: row.task, revision: row.revision });
    }
}

pub fn hold(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    task: u64,
    cause: forge::RefusalCause,
    set: forge::LimitSet,
    words: Box<[u8]>,
) {
    let forge::RefusalCause::Limit { member, configured, needed } = cause else { return };
    let room = match forge.limit_usage(&set) {
        Some(used) => needed.saturating_sub(used).max(1),
        None => needed,
    };
    work.push(Work::ForgeLimitHold {
        row: forge::LimitHold {
            task,
            member: Box::from(member.as_bytes()),
            configured,
            needed,
            revision: 0,
            at: env.wall,
            order: 0,
            room,
            set,
        },
        words,
    });
}

pub fn restore(holds: &mut Holds, row: forge::LimitHold) {
    holds
        .waiting
        .insert(row.task, Waiting { row, observed: None, queued: false })
        .expect("restored limit holds bounded by live jig tasks");
}

#[must_use]
pub fn current(forge: &forge::Domain, row: &forge::LimitHold) -> bool {
    if let Some((_, revision, held)) = forge.task_hold(row.task) {
        *revision == row.revision && held.why == tasks::Hold::ResourceUnavailable
    } else {
        false
    }
}

pub fn restart(holds: &mut Holds, work: &mut Queue<Work>) {
    for row in holds.rows() {
        queue(holds, work, &row);
    }
}

#[must_use]
pub fn figure(limits: &forge::Limits, set: &forge::LimitSet) -> Option<u64> {
    use forge::LimitSet;
    Some(u64::from(match set {
        LimitSet::Operation => return None,
        LimitSet::Entries => limits.entries,
        LimitSet::Holds | LimitSet::DesignWriters(_) => limits.holds,
        LimitSet::Tasks => limits.tasks,
        LimitSet::Changes | LimitSet::Steps => limits.changes,
        LimitSet::Subscriptions => limits.subscriptions,
        LimitSet::Watches | LimitSet::Heads => limits.client.resources,
        LimitSet::Repositories => limits.client.repositories,
    }))
}

#[must_use]
pub fn set(member: &str, operation: &[u8], resource: Option<&forge::Name>) -> forge::LimitSet {
    use forge::LimitSet;
    if member == "forge.entries" {
        return LimitSet::Entries;
    }
    if member == "forge.holds" {
        if operation == b"claim design"
            && let Some(name) = resource
        {
            return LimitSet::DesignWriters(name.clone());
        }
        return LimitSet::Holds;
    }
    if member == "forge.tasks" {
        return LimitSet::Tasks;
    }
    if member == "forge.changes" {
        return if operation == b"step change" { LimitSet::Steps } else { LimitSet::Changes };
    }
    if member == "forge.subscriptions" {
        return LimitSet::Subscriptions;
    }
    if member == "forge.client.resources" {
        return LimitSet::Watches;
    }
    if member == "forge.client.repositories" {
        return LimitSet::Repositories;
    }
    LimitSet::Operation
}

impl Holds {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
    #[must_use]
    pub fn revision(&self, task: u64) -> Option<u64> {
        Some(self.waiting.get(&task)?.row.revision)
    }
    #[must_use]
    pub fn fence(&self, task: u64) -> HoldFence {
        match self.revision(task) {
            Some(revision) => HoldFence::Revision(revision),
            None => HoldFence::Unheld,
        }
    }
    pub fn keep(&mut self, forge: &forge::Domain, mut row: forge::LimitHold) -> forge::LimitHold {
        let mut order = 0;
        for (_, waiting) in &self.waiting {
            order = order.max(waiting.row.order);
        }
        row.order = order.checked_add(1).expect("limit hold order space");
        let observed = forge.limit_usage(&row.set);
        self.waiting
            .insert(row.task, Waiting { row: row.clone(), observed, queued: false })
            .expect("one kept limit hold per live jig task");
        row
    }
    pub fn observe(&mut self, forge: &forge::Domain) -> Map<Box<[u8]>, forge::LimitSet> {
        let mut freed = Map::with_capacity(self.waiting.len());
        for row in self.rows() {
            if let Some(used) = forge.limit_usage(&row.set) {
                let waiting = self.waiting.get_mut(&row.task).expect("kept hold");
                if let Some(before) = waiting.observed
                    && used < before
                {
                    freed
                        .insert(waiting.row.member.clone(), waiting.row.set.clone())
                        .expect("at most one limit per held task");
                }
                waiting.observed = Some(used);
            }
        }
        freed
    }
    pub fn forget(&mut self, task: u64) -> bool {
        self.waiting.remove(&task).is_some()
    }
    pub fn retry(&mut self, task: u64) {
        if let Some(waiting) = self.waiting.get_mut(&task) {
            waiting.queued = false;
        }
    }
}
