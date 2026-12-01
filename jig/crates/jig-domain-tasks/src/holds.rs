//! Connector-configured, whole-set hold admission and bounded waiting
//! (domain/tasks/holds.md, 2, 5, 6 and 7). Names are opaque; the hub orders tasks and
//! never interprets a connector's path.
#![expect(
    clippy::result_large_err,
    reason = "bounded owner refusal keeps exact revision and capacity facts inline instead of allocating on refusal"
)]
use crate::domain::{Domain, Task, publish, record, task_mut};
use crate::{
    HoldKind, Holding, IdleBound, Limits, Name, New, Party, Phase, PoolSlots, Problem, Refusal, Request, ResourceKind,
    Stored, Taken, TaskRecord, Was,
};
use alloc::boxed::Box;
use jig_domain_contract::resources::Ask;
use skein_lib::{Env, List, Map, Queue, Set, Token};

/// Key for one connector-defined resource kind.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct KindKey {
    pub connector: u16,
    pub kind: u16,
}

/// A report's order is refreshed even when its name is already cached
/// (domain/tasks/holds.md, 2). Reports and pins are memory alone.
#[derive(Hash, Debug)]
pub struct Report {
    pub hold: HoldKind,
    pub order: u64,
}

fn named(domain: &Domain, name: &Name) -> bool {
    for (number, _) in &domain.names {
        let row = record(domain, *number).expect("live task");
        for holding in &row.holdings {
            if self::name(holding) == name {
                return true;
            }
        }
    }
    false
}

fn pinned(domain: &Domain, name: &Name) -> bool {
    for (_, names) in &domain.report_pins {
        if names.contains(name) {
            return true;
        }
    }
    false
}

impl Domain {
    /// Reserve the distinct names live tasks and waiting batches keep
    /// (domain/tasks/holds.md, 2). A refusal changes no pins.
    pub fn pin_reports(&mut self, owner: Token, batch: &[New]) -> Result<(), crate::CapacityCause> {
        if self.report_pins.contains_key(&owner) {
            return Ok(());
        }
        let own = self.report_names(batch)?;
        if !own.is_empty() {
            self.report_pins.insert(owner, own).expect("owners bounded by admitted core continuations");
        }
        Ok(())
    }

    /// Check room for an application's batch without reserving any report pins.
    pub fn check_report_pins(&self, batch: &[New]) -> Result<(), crate::CapacityCause> {
        self.report_names(batch)?;
        Ok(())
    }

    fn report_names(&self, batch: &[New]) -> Result<Set<Name>, crate::CapacityCause> {
        let limit = self.resources.capacity();
        let mut kept = Set::with_capacity(limit);
        for (number, _) in &self.names {
            let row = record(self, *number).expect("live task");
            for holding in &row.holdings {
                if kept.insert(name(holding).clone()).is_err() {
                    return Err(crate::CapacityCause::ResourceReports { limit });
                }
            }
        }
        for (_, names) in &self.report_pins {
            for name in names {
                if kept.insert(name.clone()).is_err() {
                    return Err(crate::CapacityCause::ResourceReports { limit });
                }
            }
        }
        let mut own = Set::with_capacity(limit);
        for member in batch {
            for holding in &member.holdings {
                let name = name(holding);
                if kept.insert(name.clone()).is_err() {
                    return Err(crate::CapacityCause::ResourceReports { limit });
                }
                own.insert(name.clone()).expect("batch names fit beside kept names");
            }
        }
        Ok(own)
    }

    /// Release a made, refused or dropped batch's reservation; repeated release is harmless.
    pub fn unpin_reports(&mut self, owner: Token) {
        self.report_pins.remove(&owner);
    }

    /// Distinct names pinned by uncommitted batches, reported or not.
    #[must_use]
    pub fn pinned_reports(&self) -> u32 {
        let mut names = Set::with_capacity(self.resources.capacity());
        for (_, pins) in &self.report_pins {
            for name in pins {
                names.insert(name.clone()).expect("pins admitted within report capacity");
            }
        }
        names.len()
    }
}

/// Cache a named report, replacing the least recently reported unkept name.
pub(crate) fn resource(domain: &mut Domain, limits: &Limits, name: Name, hold: HoldKind) {
    if !shape(limits, &name) {
        return;
    }
    domain.report_order = domain.report_order.checked_add(1).expect("report order fits u64");
    if !domain.resources.contains_key(&name) && domain.resources.len() == domain.resources.capacity() {
        let mut unused: Option<Name> = None;
        let mut oldest = u64::MAX;
        for (known, report) in &domain.resources {
            if report.order <= oldest && !named(domain, known) && !pinned(domain, known) {
                oldest = report.order;
                unused = Some(known.clone());
            }
        }
        match unused {
            Some(unused) => {
                domain.resources.remove(&unused);
            }
            None => return,
        }
    }
    let _previous = domain.resources.insert(name, Report { hold, order: domain.report_order });
}

/// Install immutable connector configuration before admission.
pub(crate) fn kinds(domain: &mut Domain, limits: &Limits, connector: u16, kinds: &[ResourceKind]) {
    assert!(
        kinds.len() <= skein_lib::length::usize_of(limits.hold_kinds),
        "connector hold kinds fit the configured bound"
    );
    for configured in kinds {
        let key = KindKey { connector, kind: configured.kind };
        if let Some(old) = domain.hold_kinds.get(&key) {
            assert!(*old == configured.hold, "hold kind cannot change while tasks live");
        } else {
            domain.hold_kinds.insert(key, configured.hold).expect("configured kind capacity");
        }
    }
}

/// Keep the latest connector count durable; a shrink changes admission but
/// leaves all current holders in place.
pub(crate) fn slots(domain: &mut Domain, env: &Env<Limits>, pool: Name, slots: u32, out: &mut Queue<Request>) {
    let limits = &env.limits;
    if !domain.ready() || !shape(limits, &pool) {
        return;
    }
    let number = match domain.pools.get(&pool) {
        Some(row) => row.number,
        None => {
            assert!(domain.pools.len() < limits.pools, "configured pool room");
            let number = domain.next_pool.checked_add(1).expect("pool number fits");
            domain.next_pool = number;
            number
        }
    };
    let row = PoolSlots { number, pool: pool.clone(), slots };
    domain.pools.insert(pool.clone(), row.clone()).expect("pool room preflighted");
    out.push(Request::Save { record: Stored::Pool(row) });
    // A slot report can both close a circle and free a held waiter (6.6–6.7).
    check_waiters(domain, env, &pool, out);
    crate::waits::pool_changed(domain);
}

/// A shrink or retained hold changes whom existing queues wait for (domain/tasks/holds.md, 7).
fn check_waiters(domain: &mut Domain, env: &Env<Limits>, resource: &Name, out: &mut Queue<Request>) {
    let mut waiters = List::with_capacity(env.limits.tasks);
    for ((_, waiter), ()) in domain.waits.waiters.range((resource.clone(), 0)..=(resource.clone(), u64::MAX)) {
        waiters.push(*waiter).expect("one waiter per task");
    }
    for waiter in waiters.into_boxed() {
        if let Err(problem) = crate::waits::check_queue(domain, &crate::compound::Staged::new(0), &env.limits, waiter) {
            crate::waits::hold_circle(domain, env, waiter, problem, out);
        }
    }
}

pub(crate) fn restore_pool(domain: &mut Domain, limits: &Limits, row: PoolSlots) -> Result<(), crate::RestoreCause> {
    assert!(!domain.pools.contains_key(&row.pool), "restore Pool({}): duplicate pool index", row.number);
    crate::stored::fit::name(&row.pool, limits)?;
    crate::stored::fit::room(crate::RestoreBound::Pools, domain.pools.len(), domain.pools.capacity())?;
    domain.next_pool = domain.next_pool.max(row.number);
    assert!(domain.pools.insert(row.pool.clone(), row) == Ok(None), "restored pool admitted");
    Ok(())
}

/// A connector knows an individual allocation vanished even though the
/// holder's pool slot remains reserved until its task releases it.
pub(crate) fn allocation_gone(
    domain: &mut Domain,
    env: &Env<Limits>,
    pool: &Name,
    task: u64,
    out: &mut Queue<Request>,
) {
    let held = match record(domain, task) {
        Some(row) if row.holds_taken => {
            let mut held = false;
            for holding in &row.holdings {
                if let Holding::Slot { pool: name, .. } = holding
                    && name == pool
                {
                    held = true;
                    break;
                }
            }
            held
        }
        Some(_) | None => false,
    };
    if held {
        crate::run::hold(domain, env, task, crate::Hold::Drift, out);
    }
}

pub(crate) fn name(holding: &Holding) -> &Name {
    match holding {
        Holding::Write { resource, .. } => resource,
        Holding::Slot { pool, .. } => pool,
    }
}

fn kind(holding: &Holding) -> u16 {
    match holding {
        Holding::Write { kind, .. } | Holding::Slot { kind, .. } => *kind,
    }
}

pub(crate) fn rule(domain: &Domain, holding: &Holding) -> Option<HoldKind> {
    let key = KindKey { connector: name(holding).connector, kind: kind(holding) };
    match domain.resources.get(name(holding)) {
        Some(report) => Some(report.hold),
        None => domain.hold_kinds.get(&key).copied(),
    }
}

fn matching(holding: &Holding, rule: HoldKind) -> bool {
    match holding {
        Holding::Write { .. } => match rule {
            HoldKind::Exclusive { .. } | HoldKind::Shared => true,
            HoldKind::Pooled { .. } => false,
        },
        Holding::Slot { .. } => match rule {
            HoldKind::Pooled { .. } | HoldKind::Shared => true,
            HoldKind::Exclusive { .. } => false,
        },
    }
}

fn shape(limits: &Limits, name: &Name) -> bool {
    if name.path.len() > skein_lib::length::usize_of(limits.hold_segments) {
        return false;
    }
    let mut bytes = 0_u32;
    for segment in &name.path {
        let Some(total) = bytes.checked_add(u32::try_from(segment.len()).unwrap_or(u32::MAX)) else {
            return false;
        };
        bytes = total;
    }
    bytes <= limits.hold_bytes
}

pub(crate) fn same(a: &Holding, b: &Holding) -> bool {
    name(a) == name(b)
}

pub(crate) fn holder(domain: &Domain, holding: &Holding) -> Option<u64> {
    let name = name(holding);
    for ((_, number), ()) in domain.waits.holders.range((name.clone(), 0)..=(name.clone(), u64::MAX)) {
        let row = record(domain, *number).expect("indexed holder");
        for held in &row.holdings {
            if same(held, holding) && rule(domain, held) != Some(HoldKind::Shared) {
                return Some(*number);
            }
        }
    }
    None
}

fn holders(domain: &Domain, holding: &Holding) -> u32 {
    let name = name(holding);
    u32::try_from(domain.waits.holders.range((name.clone(), 0)..=(name.clone(), u64::MAX)).count())
        .expect("bounded holders")
}

fn held_by(domain: &Domain, task: u64, holding: &Holding) -> bool {
    let Some(row) = record(domain, task) else { return false };
    if !row.holds_taken {
        return false;
    }
    for held in &row.holdings {
        if same(held, holding) {
            return true;
        }
    }
    false
}

fn available(domain: &Domain, holding: &Holding, extra: u32) -> bool {
    match rule(domain, holding) {
        Some(HoldKind::Shared) => true,
        Some(HoldKind::Exclusive { .. }) => holder(domain, holding).is_none() && extra == 0,
        Some(HoldKind::Pooled { .. }) => {
            let slots = match domain.pools.get(name(holding)) {
                Some(row) => row.slots,
                None => 0,
            };
            holders(domain, holding).saturating_add(extra) < slots
        }
        None => false,
    }
}

/// Current task that owns an exclusive resource, including a handed-down one.
pub(crate) fn writer_holder(domain: &Domain, resource: &Name) -> Option<u64> {
    for ((_, number), ()) in domain.waits.holders.range((resource.clone(), 0)..=(resource.clone(), u64::MAX)) {
        let row = record(domain, *number).expect("indexed holder");
        for held in &row.holdings {
            if name(held) == resource
                && match rule(domain, held) {
                    Some(HoldKind::Exclusive { .. }) => true,
                    Some(HoldKind::Pooled { .. } | HoldKind::Shared) | None => false,
                }
            {
                return Some(*number);
            }
        }
    }
    None
}

impl Domain {
    /// The first unavailable resource in this task's queued set, and a task holding it if any.
    #[must_use]
    pub fn resource_wait(&self, row: &TaskRecord) -> Option<(Name, Option<u64>)> {
        if !has_place(self, row) {
            return None;
        }
        let needed = blocked(self, row)?;
        Some((name(needed).clone(), holder(self, needed)))
    }
}

#[expect(clippy::manual_find, reason = "the step scans only the task's bounded holdings, without a closure")]
fn blocked<'a>(domain: &Domain, row: &'a TaskRecord) -> Option<&'a Holding> {
    for needed in &row.holdings {
        if !available(domain, needed, 0) {
            return Some(needed);
        }
    }
    None
}

/// Whether an opaque resource name fits the configured hold bounds.
#[must_use]
pub fn valid_name(limits: &Limits, resource: &Name) -> bool {
    shape(limits, resource)
}

fn waiting_count(domain: &Domain, holding: &Holding) -> u32 {
    let name = name(holding);
    u32::try_from(domain.waits.waiters.range((name.clone(), 0)..=(name.clone(), u64::MAX)).count())
        .expect("bounded waiters")
}

/// Preflight a complete batch without granting any of its resources.
#[expect(clippy::too_many_lines, reason = "whole-batch hold admission checks every resource before mutation")]
pub(crate) fn check_batch(domain: &Domain, limits: &Limits, creator: Party, batch: &[New]) -> Result<(), Problem> {
    for (at, new) in batch.iter().enumerate() {
        if new.holdings.len() > skein_lib::length::usize_of(limits.holdings) {
            return Err(crate::capacity::batch_problem(
                Some(new.number),
                Refusal::Holds,
                creator,
                batch,
                crate::CapacityCause::Holdings { limit: limits.holdings },
            ));
        }
        for (index, needed) in new.holdings.iter().enumerate() {
            if !shape(limits, name(needed)) {
                return Err(Problem::new(Some(new.number), Refusal::Holds));
            }
            if let Holding::Write { idle_bound: Some(bound), .. } = needed
                && !valid_idle_bound(bound)
            {
                return Err(Problem::new(Some(new.number), Refusal::Holds));
            }
            if available_access(domain, new.project, name(needed)) == crate::ResourceAccess::Unavailable {
                return Err(Problem::new(Some(new.number), Refusal::ResourceUnavailable));
            }
            let Some(rule) = rule(domain, needed) else {
                return Err(Problem::new(Some(new.number), Refusal::HoldKind));
            };
            let taken = match rule {
                HoldKind::Shared => Taken::Waits,
                HoldKind::Exclusive { taken } | HoldKind::Pooled { taken } => taken,
            };
            if !domain.resources.contains_key(name(needed)) && !matching(needed, rule) {
                return Err(Problem::new(Some(new.number), Refusal::HoldKind));
            }
            for earlier in new.holdings.iter().take(index) {
                if same(earlier, needed) {
                    return Err(Problem::new(Some(new.number), Refusal::Holds));
                }
            }
            let mut occupied = holder(domain, needed);
            let mut earlier_count = 0_u32;
            for earlier in batch.iter().take(at) {
                for prior in &earlier.holdings {
                    if same(prior, needed) {
                        occupied = Some(earlier.number);
                        earlier_count = earlier_count.saturating_add(1);
                    }
                }
            }
            let handed_down = match creator {
                Party::Task(parent) => earlier_count == 0 && held_by(domain, parent, needed),
                Party::Person(_) | Party::Deployment { .. } => false,
            };
            if handed_down && !new.dependencies.is_empty() {
                return Err(Problem::new(Some(new.number), Refusal::Holds));
            }
            let blocked = !handed_down && !available(domain, needed, earlier_count);
            if blocked {
                match taken {
                    Taken::Refuses => {
                        return Err(Problem {
                            task: Some(new.number),
                            why: Refusal::HoldTaken,
                            deferral: None,
                            recipe: None,
                            capacity: None,
                            blocked_by: match occupied {
                                Some(owner) => Some(Box::new([owner])),
                                None => None,
                            },
                        });
                    }
                    Taken::Waits => {}
                }
            }
            let mut queued = waiting_count(domain, needed);
            for earlier in batch.iter().take(at) {
                for prior in &earlier.holdings {
                    if same(prior, needed) {
                        queued = queued.saturating_add(1);
                    }
                }
            }
            if queued >= limits.hold_waiters && blocked {
                return Err(crate::capacity::batch_problem(
                    Some(new.number),
                    Refusal::Holds,
                    creator,
                    batch,
                    crate::CapacityCause::HoldWaiters { limit: limits.hold_waiters },
                ));
            }
        }
        let mut handing_down = false;
        if let Party::Task(parent) = creator {
            for needed in &new.holdings {
                if held_by(domain, parent, needed) {
                    handing_down = true;
                    break;
                }
            }
        }
        if handing_down {
            for needed in &new.holdings {
                let mut earlier_holder = false;
                for earlier in batch.iter().take(at) {
                    for prior in &earlier.holdings {
                        if same(prior, needed) {
                            earlier_holder = true;
                            break;
                        }
                    }
                }
                if earlier_holder {
                    return Err(Problem::new(Some(new.number), Refusal::HoldTaken));
                }
                let transferred = match creator {
                    Party::Task(parent) => held_by(domain, parent, needed),
                    Party::Person(_) | Party::Deployment { .. } => false,
                };
                if !transferred && !available(domain, needed, 0) {
                    return Err(Problem::new(Some(new.number), Refusal::HoldTaken));
                }
            }
        }
    }
    Ok(())
}

/// True when every required hold is free; there is no partial acquisition.
pub(crate) fn free(domain: &Domain, number: u64) -> bool {
    let row = record(domain, number).expect("waiting task live");
    for needed in &row.holdings {
        if available_access(domain, row.project, name(needed)) == crate::ResourceAccess::Unavailable
            || !available(domain, needed, 0)
        {
            return false;
        }
    }
    true
}

fn priority(domain: &Domain, number: u64, bound: u32) -> Option<u32> {
    let mut current = Some(number);
    for _ in 0..bound {
        let Some(at) = current else { break };
        let row = record(domain, at).expect("live ancestor");
        if let Some(priority) = row.tracked {
            return Some(priority);
        }
        current = match row.requester {
            Party::Task(parent) => Some(parent),
            Party::Person(_) | Party::Deployment { .. } => None,
        };
    }
    None
}

/// Order goal-serving tasks first, lower priority number first, then earlier
/// hold wait (or creation), then lower task number (domain/tasks/holds.md, 2).
pub(crate) fn earlier(domain: &Domain, left: u64, right: u64, limits: &Limits) -> bool {
    let lp = priority(domain, left, limits.tasks);
    let rp = priority(domain, right, limits.tasks);
    match (lp, rp) {
        (Some(lp), Some(rp)) if lp != rp => return lp < rp,
        (Some(_), None) => return true,
        (None, Some(_)) => return false,
        (Some(_), Some(_)) | (None, None) => {}
    }
    let l = record(domain, left).expect("candidate live");
    let r = record(domain, right).expect("candidate live");
    let lt = l.hold_wait_since.unwrap_or(l.created_at);
    let rt = r.hold_wait_since.unwrap_or(r.created_at);
    lt < rt || (lt == rt && left < right)
}

/// Select the earliest eligible whole-set waiter, independent of arena order.
pub(crate) fn next_ready(domain: &Domain, limits: &Limits) -> Option<u64> {
    let mut selected = None;
    for (number, _) in &domain.names {
        let row = record(domain, *number).expect("indexed live task");
        if row.phase != Phase::Waiting
            || row.holdings.is_empty()
            || !domain.dependencies_ready(row)
            || !free(domain, *number)
        {
            continue;
        }
        selected = match selected {
            Some(old) if earlier(domain, old, *number, limits) => Some(old),
            Some(_) | None => Some(*number),
        };
    }
    selected
}

/// Persist a wait start once; the expiry is projected from the wall clock.
pub(crate) fn wait(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let row = record(domain, number).expect("waiting task live");
    if row.hold_wait_since.is_some() || row.holdings.is_empty() {
        return;
    }
    let Some(needed) = blocked(domain, row) else { return };
    let resource = name(needed).clone();
    task_mut(domain, number).expect("waiting task live").record.hold_wait_since = Some(env.wall);
    if let Err(problem) = crate::waits::check_queue(domain, &crate::compound::Staged::new(0), &env.limits, number) {
        crate::waits::hold_circle(domain, env, number, problem, out);
        return;
    }
    publish(domain, env, number, out);
    let place = place(domain, &env.limits, number, &resource);
    out.push(Request::Waiting { task: number, resource, place });
    let due = env.now.saturating_add(env.limits.hold_wait);
    domain.hold_alarms.arm(number, due).expect("one alarm per task");
}

/// Where `number` stands among the queued waiters for `resource`, counting from 1.
fn place(domain: &Domain, limits: &Limits, number: u64, resource: &Name) -> u32 {
    let mut place = 1_u32;
    for ((_, other), ()) in domain.waits.waiters.range((resource.clone(), 0)..=(resource.clone(), u64::MAX)) {
        if *other != number {
            let row = record(domain, *other).expect("indexed live task");
            if has_place(domain, row) && earlier(domain, *other, number, limits) {
                for needed in &row.holdings {
                    if name(needed) == resource {
                        place = place.saturating_add(1);
                        break;
                    }
                }
            }
        }
    }
    place
}

/// A waiting task given a dependency leaves its queues, keeping when it began to wait: its
/// bound stops while the dependency is pending (domain/tasks/holds.md, 2).
pub(crate) fn leave(domain: &mut Domain, number: u64) {
    domain.hold_alarms.cancel(number);
}

/// A task that left its queues comes back at its place once its dependencies are done again,
/// its bound counted afresh from then (domain/tasks/holds.md, 2).
pub(crate) fn back(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let Some(row) = record(domain, number) else { return };
    if !queued(domain, row) {
        return;
    }
    let resource = match blocked(domain, row) {
        Some(needed) => Some(name(needed).clone()),
        None => None,
    };
    if let Err(problem) = crate::waits::check_queue(domain, &crate::compound::Staged::new(0), &env.limits, number) {
        crate::waits::hold_circle(domain, env, number, problem, out);
        return;
    }
    task_mut(domain, number).expect("returning task live").record.hold_bound_since = Some(env.wall);
    publish(domain, env, number, out);
    let due = env.now.saturating_add(env.limits.hold_wait);
    domain.hold_alarms.arm(number, due).expect("one alarm per task");
    let Some(resource) = resource else { return };
    let place = place(domain, &env.limits, number, &resource);
    out.push(Request::Waiting { task: number, resource, place });
}

/// In a queue: waiting for holds once dependencies permit starting (domain/tasks/holds.md, 2;
/// domain/connectors-procedures.md, 1.1).
pub(crate) fn queued(domain: &Domain, row: &TaskRecord) -> bool {
    row.phase == Phase::Waiting && row.hold_wait_since.is_some() && !row.holds_taken && domain.dependencies_ready(row)
}

// A sourced wait hold keeps its queue rank but is not eligible to take
// resources or to be held a second time by the resource's clock.
pub(crate) fn kept_place(row: &TaskRecord) -> bool {
    if let Phase::Held { was: Was::Waiting, why: crate::Hold::Waited | crate::Hold::Deadline, source: Some(source) } =
        &row.phase
        && let crate::HoldSource::Wait { .. } = source.as_ref()
    {
        row.hold_wait_since.is_some()
    } else {
        false
    }
}

pub(crate) fn has_place(domain: &Domain, row: &TaskRecord) -> bool {
    queued(domain, row) || (kept_place(row) && !row.holds_taken && domain.dependencies_ready(row))
}

/// Take every resource in the same commit as activation.
pub(crate) fn take(domain: &mut Domain, number: u64, out: &mut Queue<Request>) {
    let holdings = record(domain, number).expect("waiting task live").holdings.clone();
    let row = task_mut(domain, number).expect("waiting task live");
    row.record.holds_taken = true;
    row.record.hold_wait_since = None;
    row.record.hold_bound_since = None;
    domain.hold_alarms.cancel(number);
    let mut taken = List::with_capacity(u32::try_from(holdings.len()).expect("bounded task holdings"));
    for holding in holdings {
        if rule(domain, &holding) != Some(HoldKind::Shared) {
            taken.push(holding).expect("bounded task holdings");
        }
    }
    if !taken.is_empty() {
        out.push(Request::Taken { task: number, holdings: taken.into_boxed() });
    }
}

/// Hold a task whose configured wait bound elapsed, retaining no resource.
pub(crate) fn expire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if let Some(number) = domain.hold_alarms.expire(env.now) {
        let waiting = match record(domain, number) {
            Some(row) => queued(domain, row),
            None => false,
        };
        if waiting {
            crate::run::hold(domain, env, number, crate::Hold::HoldsWaited, out);
        }
    }
}

/// Forget a settled task's whole hold set before the next readiness pass.
pub(crate) fn release(domain: &mut Domain, row: &TaskRecord, out: &mut Queue<Request>) {
    domain.hold_alarms.cancel(row.number);
    for holding in &row.holdings {
        if row.holds_taken || claimed(domain, holding) {
            released(domain, row.number, holding, out);
        }
    }
}

pub(crate) fn released(domain: &Domain, task: u64, holding: &Holding, out: &mut Queue<Request>) {
    if rule(domain, holding) != Some(HoldKind::Shared) {
        out.push(Request::HoldReleased { task, resource: name(holding).clone() });
    }
}

pub(crate) fn claimed(domain: &Domain, holding: &Holding) -> bool {
    if let Holding::Write { .. } = holding { rule(domain, holding) != Some(HoldKind::Shared) } else { false }
}

fn told(domain: &Domain, row: &TaskRecord, holding: &Holding) -> bool {
    if row.holds_taken { rule(domain, holding) != Some(HoldKind::Shared) } else { claimed(domain, holding) }
}

pub(crate) fn claim(domain: &Domain, task: u64, out: &mut Queue<Request>) {
    let row = record(domain, task).expect("made task live");
    if row.holds_taken {
        return;
    }
    for holding in &row.holdings {
        if claimed(domain, holding) {
            let resource = name(holding).clone();
            let context = domain.task_context(task).expect("claim has its admitted task facts");
            out.push(Request::ResourceNotice {
                connector: resource.connector,
                ask: Ask::HoldClaimed { task, resource, context },
            });
        }
    }
}

/// Replay declarations not yet represented by a restored taking.
pub(crate) fn restored_claims(domain: &Domain, connector: u16) -> Box<[Ask]> {
    let mut claims = List::uncapped();
    for (task, _) in &domain.names {
        let row = record(domain, *task).expect("live task");
        if row.holds_taken {
            continue;
        }
        for holding in &row.holdings {
            let resource = name(holding);
            if resource.connector == connector
                && claimed(domain, holding)
                && let Some(context) = domain.task_context(*task)
            {
                claims
                    .push(Ask::HoldClaimed { task: *task, resource: resource.clone(), context })
                    .expect("one claim per declared hold");
            }
        }
    }
    claims.into_boxed()
}

/// The first published holder facts changed in a task decision. A hold's owner is
/// fixed by its placement number, so comparing `placed` covers `placed_person` too.
#[derive(Hash, Debug)]
pub(crate) struct HolderFacts {
    phase: Phase,
    in_grace: bool,
    requester: Party,
    milestone: u64,
    placed: Option<u64>,
    closer: Option<u64>,
}

pub(crate) fn observe_move(changed: &mut Map<u64, HolderFacts>, live: &Task) {
    let Some(before) = live.published.as_deref() else { return };
    let row = &live.record;
    if row.holdings.is_empty()
        || (before.phase == row.phase
            && before.placed == row.placed
            && before.closer == row.closer
            && before.grace.is_some() == row.grace.is_some()
            && before.requester == row.requester
            && before.milestone == row.milestone)
        || changed.contains_key(&row.number)
    {
        return;
    }
    let facts = HolderFacts {
        phase: before.phase.clone(),
        in_grace: before.grace.is_some(),
        requester: before.requester,
        milestone: before.milestone,
        placed: before.placed,
        closer: before.closer,
    };
    changed.insert(row.number, facts).expect("one baseline per changed holder");
}

pub(crate) fn flush_moves(domain: &mut Domain, was_ready: bool, output_start: u32, out: &mut Queue<Request>) {
    if domain.holder_changes.is_empty() {
        return;
    }
    let changed = core::mem::replace(&mut domain.holder_changes, Map::uncapped());
    if !was_ready {
        return;
    }
    // A taking gets the final context when routed. A release must not be followed
    // by a refresh, even if the same connector owns another resource of the task.
    let mut covered = Set::with_capacity(u32::MAX);
    for request in out.iter().skip(skein_lib::usize_of(output_start)) {
        if let Request::Taken { task, holdings } = request {
            for holding in holdings {
                cover(&changed, &mut covered, *task, name(holding).connector);
            }
        } else if let Request::HoldReleased { task, resource } = request {
            cover(&changed, &mut covered, *task, resource.connector);
        }
    }
    for (&task, before) in &changed {
        if let Some(row) = record(domain, task)
            && (before.phase != row.phase
                || before.placed != row.placed
                || before.closer != row.closer
                || before.in_grace != row.grace.is_some()
                || before.requester != row.requester
                || before.milestone != row.milestone)
        {
            holder_moved(domain, row, &mut covered, out);
        }
    }
}

fn cover(changed: &Map<u64, HolderFacts>, covered: &mut Set<(u64, u16)>, task: u64, connector: u16) {
    if changed.contains_key(&task) {
        covered.insert((task, connector)).expect("subset of this decision's connector notices");
    }
}

pub(crate) fn holder_moved(domain: &Domain, row: &TaskRecord, covered: &mut Set<(u64, u16)>, out: &mut Queue<Request>) {
    let task = row.number;
    for holding in &row.holdings {
        let connector = name(holding).connector;
        if told(domain, row, holding) && covered.insert((task, connector)).expect("at most one entry per hold") {
            let context = domain.task_context(task).expect("moved holder is live");
            out.push(Request::ResourceNotice { connector, ask: Ask::HolderMoved { task, context } });
        }
    }
}

pub(crate) fn standing(domain: &Domain, connector: u16) -> Box<[(u64, Name)]> {
    let mut holds = List::with_capacity(domain.waits.holders.capacity());
    for (number, _) in &domain.names {
        let row = record(domain, *number).expect("live task");
        if row.holds_taken {
            for holding in &row.holdings {
                if name(holding).connector == connector && rule(domain, holding) != Some(HoldKind::Shared) {
                    holds.push((*number, name(holding).clone())).expect("subset of bounded live holds");
                }
            }
        }
    }
    holds.into_boxed()
}

fn valid_idle_bound(bound: &IdleBound) -> bool {
    // Leave room for `Idle since YYYY-MM-DDTHH:MMZ: ` in a 512-byte hold account.
    bound.span.as_nanos() != 0 && bound.words.len() <= 482 && skein_lib::bytes::is_utf8(&bound.words)
}

pub(crate) fn idle_bound(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    name: &Name,
    bound: Option<IdleBound>,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return;
    }
    if let Some(bound) = &bound
        && !valid_idle_bound(bound)
    {
        return;
    }
    let Some(row) = task_mut(domain, task) else { return };
    if !row.record.holds_taken {
        return;
    }
    for holding in &mut row.record.holdings {
        if let Holding::Write { resource, idle_bound, .. } = holding
            && resource == name
        {
            if *idle_bound != bound {
                *idle_bound = bound;
                publish(domain, env, task, out);
            }
            return;
        }
    }
}

/// A connector's failed-resource cleanup can leave its resource for the tree root.
/// Transfer ownership before the failed task ends, so admission still sees a holder.
pub(crate) fn retained(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    root: u64,
    holding: &Holding,
    out: &mut Queue<Request>,
) {
    if !domain.ready() || task == root || !valid_name(&env.limits, name(holding)) {
        return;
    }
    let Some(child) = record(domain, task) else { return };
    if child.root != root || !child.holds_taken {
        return;
    }
    let closing = match &child.phase {
        Phase::Closing(closing) | Phase::Held { was: Was::Closing(closing), .. } => closing,
        Phase::Waiting | Phase::Active(_) | Phase::Held { .. } | Phase::Ended(_) => return,
    };
    if closing.stage != crate::Stage::Releases {
        return;
    }
    match closing.ending {
        crate::Ending::Failed { .. } => {}
        crate::Ending::Done(_) | crate::Ending::Cancelled { .. } => return,
    }
    let Some(parent) = record(domain, root) else { return };
    if parent.root != root || !parent.holds_taken {
        return;
    }
    for held in &parent.holdings {
        if same(held, holding) {
            return;
        }
    }
    let capacity = env.limits.tasks.checked_mul(env.limits.holdings).expect("bounded live holds");
    if parent.holdings.len() >= skein_lib::length::usize_of(capacity) {
        return;
    }
    let mut kept = List::with_capacity(capacity);
    let mut found = None;
    for held in &child.holdings {
        if same(held, holding) {
            found = Some(held);
        } else {
            kept.push(held.clone()).expect("child holds bounded");
        }
    }
    let Some(held) = found else { return };
    // Keep the existing bound, not a new policy from the transfer's selector.
    let holding = held.clone();
    let mut owned = List::with_capacity(capacity);
    for held in &parent.holdings {
        owned.push(held.clone()).expect("root holds bounded");
    }
    owned.push(holding.clone()).expect("tree holds bounded");
    task_mut(domain, task).expect("retained child live").record.holdings = kept.into_boxed();
    task_mut(domain, root).expect("retaining root live").record.holdings = owned.into_boxed();
    publish(domain, env, task, out);
    publish(domain, env, root, out);
    if rule(domain, &holding) != Some(HoldKind::Shared) {
        released(domain, task, &holding, out);
        out.push(Request::Taken { task: root, holdings: Box::new([holding.clone()]) });
    }
    check_waiters(domain, env, name(&holding), out);
}

/// Rebuild the wall-projected wait timers after all live rows were restored.
pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>) {
    for (number, _) in &domain.names {
        let row = record(domain, *number).expect("restored live row");
        if queued(domain, row)
            && let Some(since) = row.hold_wait_since
        {
            let since = match row.hold_bound_since {
                Some(bound) => bound,
                None => since,
            };
            let until = since.as_nanos().saturating_add(env.limits.hold_wait.as_nanos());
            let remaining = until.saturating_sub(env.wall.as_nanos());
            let due = env.now.saturating_add(skein_lib::Duration::from_nanos(remaining));
            domain.hold_alarms.arm(*number, due).expect("one restored alarm per waiting task");
        }
    }
}

/// Project-local access key; holds themselves remain global by name.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct ResourceKey {
    project: u32,
    name: Name,
}

pub(crate) fn available_access(domain: &Domain, project: u32, name: &Name) -> crate::ResourceAccess {
    match domain.resource_access.get(&ResourceKey { project, name: name.clone() }) {
        Some(access) => *access,
        None if domain.resource_access_full => crate::ResourceAccess::Unavailable,
        None => crate::ResourceAccess::Writable,
    }
}

pub(crate) fn access(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    name: Name,
    access: crate::ResourceAccess,
    out: &mut Queue<Request>,
) {
    if !shape(&env.limits, &name) {
        return;
    }
    let key = ResourceKey { project, name: name.clone() };
    if access == crate::ResourceAccess::Writable && !domain.resource_access_full {
        domain.resource_access.remove(&key);
    } else if domain.resource_access.insert(key, access).is_err() {
        domain.resource_access_full = true;
    }
    let mut stopped = List::with_capacity(env.limits.tasks);
    for (number, _) in &domain.names {
        let row = record(domain, *number).expect("live task");
        if row.project != project {
            continue;
        }
        let mut unavailable = false;
        if access == crate::ResourceAccess::Unavailable {
            for holding in &row.holdings {
                unavailable |= self::name(holding) == &name;
            }
        }
        let mut forbidden = false;
        if access != crate::ResourceAccess::Writable
            && let Some(slot) = domain.writers.get(&name)
        {
            match slot.saved.writer {
                crate::Writer::Run { task, .. } => forbidden = task == *number,
                crate::Writer::Effect { .. } => {}
            }
        }
        if unavailable || forbidden {
            stopped
                .push((
                    *number,
                    if unavailable { crate::Hold::ResourceUnavailable } else { crate::Hold::ResourceAccess },
                ))
                .expect("bounded live tasks");
        }
    }
    for (number, why) in stopped.into_boxed() {
        crate::run::hold(domain, env, number, why, out);
    }
}
