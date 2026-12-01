//! The waits of a tier's run (temper/docs/design/domain/forge/waits.md, 11).
use super::{post, red};
use crate::{Domain, Limits, Request, TierBranch, TierRow, domain, room, waits};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_forge::api::Error;
use skein_lib::{Decimal, Duration, Env, List, Map, Queue, Set, Wall, bytes};
use temper_client_protocol_wire::waits as code;
use temper_engine_domain_forge_change::{Clock, Execution};
use temper_engine_domain_forge_tiers::Part;

#[derive(Debug, Hash)]
pub(super) struct State {
    since: Map<u64, Wall>,
    errors: Map<u64, Error>,
    due: Map<u64, Due>,
    blocked: Set<u64>,
}

#[derive(Debug, Hash)]
struct Due {
    at: Wall,
    woken: bool,
}

impl State {
    pub(super) fn new() -> Self {
        // Each table keeps at most one value per live tier task.
        Self {
            since: Map::uncapped(),
            errors: Map::uncapped(),
            due: Map::uncapped(),
            blocked: Set::with_capacity(u32::MAX),
        }
    }
}

pub(super) fn advanced(d: &mut Domain, task: u64, wall: Wall) {
    d.tier_ops.wait.since.insert(task, wall).expect("one clock per live tier run");
    d.tier_ops.wait.errors.remove(&task);
    d.tier_ops.wait.due.remove(&task);
    waits::changed(d, task);
}

pub(super) fn read_error(d: &mut Domain, task: u64, error: Error) {
    d.tier_ops.wait.errors.insert(task, error).expect("one last answer per live tier run");
}

pub(super) fn forget(d: &mut Domain, task: u64) {
    d.tier_ops.wait.since.remove(&task);
    d.tier_ops.wait.errors.remove(&task);
    d.tier_ops.wait.due.remove(&task);
    d.tier_ops.wait.blocked.remove(&task);
    room::leave_tier(d, task);
    waits::forget(d, task);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum On {
    Next,
    Write(u64),
    Report(u64),
    Jobs(u64),
    Execution(Option<u64>),
    Runner(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Step {
    code: u32,
    on: On,
}

fn branch(code: u32, branch: TierBranch) -> Step {
    Step {
        code,
        on: match branch {
            TierBranch::Pending { entry } => On::Write(entry),
            TierBranch::Absent | TierBranch::Made => On::Next,
        },
    }
}

pub(super) fn stage(d: &Domain, row: &TierRow) -> Step {
    if post::active(row) {
        let entry = match &row.posting {
            Some(posting) => posting.entry,
            None => None,
        };
        let on = match entry {
            Some(entry) => On::Write(entry),
            None => On::Next,
        };
        return Step { code: code::TIER_POSTING, on };
    }
    if let Some(probe) = &row.probe
        && super::cleans_probe(row, probe)
        && probe.branch != TierBranch::Absent
    {
        return branch(code::TIER_CLEANING_UP, probe.branch);
    }
    if let Some(result) = &row.result {
        if row.branch != TierBranch::Absent {
            return branch(code::TIER_CLEANING_UP, row.branch);
        }
        if let Some(red::Fetch::Run { .. } | red::Fetch::Jobs { .. }) =
            d.tier_ops.reds.get(&(row.repository, row.tier.clone()))
        {
            return Step { code: code::TIER_REPORT, on: On::Jobs(result.run.id) };
        }
        return Step { code: code::TIER_POSTING, on: On::Next };
    }
    if row.branch != TierBranch::Made {
        return branch(code::TIER_BRANCH, row.branch);
    }
    if let Some(run) = &row.record.run
        && let Part::Probe { .. } = run.part
    {
        let probe = match &row.probe {
            Some(probe) => probe.branch,
            None => TierBranch::Absent,
        };
        if probe != TierBranch::Made {
            return branch(code::TIER_PROBING, probe);
        }
    }
    if let Some(flight) = &row.flight {
        if flight.waiting {
            return Step { code: code::TIER_DISPATCHING, on: On::Write(flight.entry) };
        }
        if let Some(report) = &flight.report {
            return Step { code: code::TIER_REPORT, on: On::Report(report.id) };
        }
        if flight.start.is_some() && flight.pending.is_empty() && flight.fault.is_none() {
            if let Some(follow) = d.tier_ops.follows.get(&(row.repository, row.tier.clone()))
                && let Some(run) = &follow.run
                && run.state == skein_forge::api::RunState::Completed
            {
                return Step { code: code::TIER_REPORT, on: On::Jobs(run.id) };
            }
            if let Some(clock) = runner(row) {
                return Step { code: code::TIER_RUNNER, on: On::Runner(clock.run) };
            }
            return Step { code: code::TIER_RUNNING, on: On::Execution(flight.run) };
        }
    }
    Step { code: code::TIER_DISPATCHING, on: On::Next }
}

fn runner(row: &TierRow) -> Option<Clock> {
    let clock = row.flight.as_ref()?.clock?;
    if clock.seen == Execution::Waiting { Some(clock) } else { None }
}

pub(super) fn runner_deadline(d: &Domain, forge: u16, clock: Clock, limit: Duration) -> Option<Wall> {
    if clock.seen != Execution::Waiting {
        return None;
    }
    let remaining = limit.as_nanos().saturating_sub(clock.waited.as_nanos());
    domain::outage::wall_bound(d, forge, clock.at, Duration::from_nanos(remaining))
}

fn step_wait(step: u32, thing: Option<Thing>, since: Wall, bound: ReportedBound) -> Reported {
    let mut things = List::with_capacity(u32::from(thing.is_some()));
    if let Some(thing) = thing {
        things.push(thing).expect("one thing per tier step");
    }
    Reported { kind: WaitKind::Step, object: WaitObject::Procedure { step, things }, since, bound }
}

fn thing(what: u32, number: u64) -> Thing {
    Thing { what, number, owner: None }
}

fn figure(d: &Domain, forge: u16, step: u32, on: Option<Thing>, since: Wall, span: Duration) -> Reported {
    let Some(at) = domain::outage::wall_bound(d, forge, since, span) else {
        return domain::outage::behind(d, forge, step, since).expect("a current outage");
    };
    let bound = if at == waits::step_bound(since, span) {
        ReportedBound::Figure(AtBound::Hold)
    } else {
        ReportedBound::At { at, then: AtBound::Hold }
    };
    step_wait(step, on, since, bound)
}

fn current(d: &Domain, env: &Env<Limits>, row: &TierRow, task: u64) -> Option<Reported> {
    if row.held.is_some() {
        return None;
    }
    let started = d.restore_started.unwrap_or(env.wall);
    let since = d.tier_ops.wait.since.get(&task).copied().unwrap_or(started);
    let forge = row.repository.forge;
    let step = stage(d, row);
    if d.restore_started.is_some() && (!domain::repository_fresh(d, row.repository) || !domain::entries_looked(d, task))
    {
        let fresh = thing(code::THING_FRESH_READS, u64::from(forge));
        return Some(figure(d, forge, step.code, Some(fresh), started, env.limits.waits.step));
    }
    if let Some(wait) = room::waited_by(d, &env.limits, room::Waiter::Tier(task), step.code) {
        return Some(if wait.bound == ReportedBound::None(Unbounded::Outage) {
            domain::outage::behind(d, forge, step.code, wait.since).expect("the room wait's outage")
        } else {
            wait
        });
    }
    if d.tier_ops.wait.blocked.contains(&task)
        && let Some(owner) = dispatch_blocker(d, task)
    {
        return Some(step_wait(
            code::TIER_DISPATCHING,
            Some(thing(code::THING_TASK, owner)),
            since,
            ReportedBound::None(Unbounded::Behind(owner)),
        ));
    }
    Some(match step.on {
        On::Runner(run) => {
            let clock = runner(row).expect("runner stage has a clock");
            match runner_deadline(d, forge, clock, env.limits.change_policy.runner_wait) {
                Some(at) => step_wait(
                    step.code,
                    Some(thing(code::THING_RUN, run)),
                    since,
                    ReportedBound::At { at: at.max(since), then: AtBound::Hold },
                ),
                None => domain::outage::behind(d, forge, step.code, since).expect("a current outage"),
            }
        }
        On::Execution(run) => {
            let on = match run {
                Some(run) => Some(thing(code::THING_RUN, run)),
                None => None,
            };
            step_wait(step.code, on, since, ReportedBound::None(Unbounded::NoDeadline))
        }
        On::Next | On::Write(_) | On::Report(_) | On::Jobs(_) => {
            let on = match step.on {
                On::Write(number) => Some(Thing { what: code::THING_ENTRY, number, owner: Some(task) }),
                On::Report(run) | On::Jobs(run) => Some(thing(code::THING_RUN, run)),
                On::Next => None,
                On::Execution(_) | On::Runner(_) => unreachable!("both execution waits have their own bounds"),
            };
            figure(d, forge, step.code, on, since, env.limits.waits.step)
        }
    })
}

pub(crate) fn report(d: &mut Domain, env: &Env<Limits>, task: u64) -> List<Reported> {
    let mut waits = List::with_capacity(1);
    let wait = match d.tier_task(task) {
        Some(row) => current(d, env, row, task),
        None => None,
    };
    let at = match &wait {
        Some(wait) => deadline_of(wait, &env.limits),
        None => None,
    };
    match at {
        Some(at) => {
            let prior = match d.tier_ops.wait.due.get(&task) {
                Some(due) => Some(due.at),
                None => None,
            };
            if prior != Some(at) {
                d.tier_ops.wait.due.insert(task, Due { at, woken: false }).expect("one bound per live tier task");
            }
        }
        None => {
            d.tier_ops.wait.due.remove(&task);
        }
    }
    if let Some(wait) = wait {
        waits.push(wait).expect("one wait per tier task");
    }
    waits
}

fn deadline_of(wait: &Reported, limits: &Limits) -> Option<Wall> {
    if wait.kind != WaitKind::Step {
        return None; // The outbox line owns room's alarm.
    }
    match wait.bound {
        ReportedBound::Figure(AtBound::Hold) => Some(waits::step_bound(wait.since, limits.waits.step)),
        ReportedBound::At { at, then: AtBound::Hold } => Some(at),
        ReportedBound::Figure(AtBound::PassUp | AtBound::GiveUp | AtBound::Overdue)
        | ReportedBound::At { then: AtBound::PassUp | AtBound::GiveUp | AtBound::Overdue, .. }
        | ReportedBound::None(_) => None,
    }
}

pub(crate) fn deadline(d: &Domain) -> Option<Wall> {
    let mut first: Option<Wall> = None;
    for (_, due) in &d.tier_ops.wait.due {
        if !due.woken {
            first = Some(match first {
                Some(prior) => prior.min(due.at),
                None => due.at,
            });
        }
    }
    first
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut tasks = List::with_capacity(d.tier_ops.wait.due.len());
    for (task, due) in &d.tier_ops.wait.due {
        if !due.woken && due.at <= env.wall {
            tasks.push(*task).expect("one deadline per live tier task");
        }
    }
    for task in tasks.into_boxed() {
        d.tier_ops.wait.due.get_mut(&task).expect("due tier task").woken = true;
        domain::wake_once(out, task);
    }
}

/// Recheck the same report before holding: an answer or newly free room could have moved it.
pub(super) fn expired(d: &Domain, env: &Env<Limits>, row: &TierRow, task: u64) -> Option<Box<[u8]>> {
    let wait = current(d, env, row, task)?;
    let WaitObject::Procedure { step, things } = &wait.object else { return None };
    let name = code::step_name(*step).expect("named tier step");
    if wait.kind == WaitKind::Room {
        let holder = room::expired(d, env, room::Waiter::Tier(task))?;
        return Some(waits::stalled_words(
            name,
            env.limits.waits.room,
            &bytes::concat(&[b"room in the forge's outbox, ", &holder]),
            None,
        ));
    }
    let target = things.as_slice().first();
    if target.is_none() && room::place(d, room::Waiter::Tier(task)).is_some() {
        // Room is available now: the elapsed room wait was not a stalled write.
        return None;
    }
    if *step == code::TIER_RUNNER
        && let Some(Thing { what: code::THING_RUN, .. }) = target
    {
        return None;
    }
    if deadline_of(&wait, &env.limits)? > env.wall {
        return None;
    }
    let mut last = None;
    let what = match target {
        Some(Thing { what: code::THING_ENTRY, number, .. }) => {
            bytes::concat(&[b"entry ", Decimal::of(*number).as_bytes(), b" of task ", Decimal::of(task).as_bytes()])
        }
        Some(Thing { what: code::THING_FRESH_READS, number, .. }) => {
            bytes::concat(&[b"forge ", Decimal::of(*number).as_bytes(), b"'s fresh reads since the start"])
        }
        Some(Thing { what: code::THING_RUN, number, .. }) => {
            if let Some(error) = d.tier_ops.wait.errors.get(&task) {
                last = Some(crate::effect_words::error_words(*error));
            }
            let read = if let On::Jobs(_) = stage(d, row).on { b"'s jobs".as_slice() } else { b"'s report".as_slice() };
            bytes::concat(&[b"run ", Decimal::of(*number).as_bytes(), read])
        }
        Some(_) | None => Box::from(b"the next forge operation".as_slice()),
    };
    Some(waits::stalled_words(name, env.limits.waits.step, &what, last.as_deref()))
}

pub(super) fn blocker(d: &Domain, follow: &crate::runs::Follow) -> Option<u64> {
    if !follow.waiting && !follow.writes.is_empty() {
        crate::runs::blocking(d, follow.repository, &follow.workflow, follow.commit, &follow.inputs, Some(follow.task))
    } else {
        None
    }
}

pub(super) fn blocking(d: &mut Domain, task: u64, blocked: bool) {
    if blocked {
        d.tier_ops.wait.blocked.insert(task).expect("one blocker per live tier task");
    } else {
        d.tier_ops.wait.blocked.remove(&task);
    }
}

/// A blocking flight can settle without stepping the tier waiting for it.
pub(crate) fn refresh_blocked(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut cleared = List::with_capacity(d.tier_ops.wait.blocked.len());
    for task in &d.tier_ops.wait.blocked {
        if dispatch_blocker(d, *task).is_none() {
            cleared.push(*task).expect("one blocker per live tier task");
        }
        d.wait_reports.changed(*task);
    }
    for task in cleared.into_boxed() {
        blocking(d, task, false);
        advanced(d, task, env.wall);
        domain::wake_once(out, task);
    }
}

fn dispatch_blocker(d: &Domain, task: u64) -> Option<u64> {
    let row = d.tier_task(task)?;
    let follow = d.tier_ops.follows.get(&(row.repository, row.tier.clone()))?;
    blocker(d, follow)
}
