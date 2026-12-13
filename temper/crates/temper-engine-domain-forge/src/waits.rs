//! The forge's replacement wait reports (temper/docs/design/domain/forge/waits.md, 2).
use crate::domain::outage;
use crate::tiers::wait as tier;
use crate::{Domain, Limits, Request, room};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::waits::{
    AtBound, ReportRefusal, Reported, ReportedBound, Unbounded, WaitKind, WaitObject,
};
use skein_lib::{Env, List, Map, Queue, Set, Wall};
use temper_client_protocol_wire::waits as code;

mod change;
mod closer;
pub(crate) mod follow;
pub(crate) mod landing;
pub(crate) mod relay_answer;

#[derive(Debug, Hash)]
pub(crate) struct State {
    // An absent report is equivalent to an empty report, except at catch-up.
    last: Map<u64, List<Reported>>,
    dirty: Set<u64>,
    changes: Map<u64, change::Observed>,
    follows: Map<u64, follow::Progress>,
    relay_answers: Set<u64>,
    holders: Option<room::Holders>,
    forming_room: Option<FormingRoom>,
    forming_waiters: Set<u64>,
    forming_due: Map<u64, Wall>,
    catch_up_tasks: Option<List<u64>>,
    catch_up_at: Option<Wall>,
    refusal: Option<(u64, ReportRefusal)>,
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct FormingRoom {
    holders: Box<[u64]>,
    oldest: Option<u64>,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            last: Map::uncapped(),
            dirty: Set::with_capacity(u32::MAX),
            changes: Map::uncapped(),
            follows: Map::uncapped(),
            relay_answers: Set::with_capacity(u32::MAX),
            holders: None,
            forming_room: None,
            forming_waiters: Set::with_capacity(u32::MAX),
            forming_due: Map::uncapped(),
            catch_up_tasks: None,
            catch_up_at: None,
            refusal: None,
        }
    }

    pub(crate) fn pending(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub(crate) fn changed(&mut self, task: u64) {
        self.dirty.insert(task).expect("one pending report per task");
    }
}

impl Domain {
    /// Supply the live procedures for catch-up, including those that have no connector row yet.
    pub fn prepare_wait_catch_up(&mut self, tasks: List<u64>) {
        self.wait_reports.catch_up_tasks = Some(tasks);
    }

    /// A copy's landing wait travels only while the chat holds its topic and has not begun to close.
    #[must_use]
    pub fn reports_copy_waits(&self, task: u64) -> bool {
        if self.copy(task).is_none()
            || self.releases.contains_key(&task)
            || self.topic_subscriber(task, &crate::Topic::Copy { holder: task }).is_none()
        {
            return false;
        }
        if let Some(context) = self.holding_context(task) {
            return !crate::copy_closed(&context.phase, context.in_grace);
        }
        true
    }

    /// The first refusal is a fault of this connector, not a procedure event.
    #[must_use]
    pub const fn inspection_wait_refusal(&self) -> Option<(u64, ReportRefusal)> {
        self.wait_reports.refusal
    }
}

fn procedures(d: &Domain) -> Set<u64> {
    let mut tasks = Set::with_capacity(
        d.changes
            .len()
            .saturating_add(d.landing.rows.len())
            .saturating_add(d.closing.rows.len())
            .saturating_add(d.follow_rows.len())
            .saturating_add(d.tiers.len()),
    );
    for (_, row) in &d.follow_rows {
        if let Some(task) = row.task
            && row.stopped.is_none()
        {
            tasks.insert(task).expect("follow task");
        }
    }
    for (task, _) in &d.changes {
        tasks.insert(*task).expect("change task");
    }
    for (task, _) in &d.landing.rows {
        tasks.insert(*task).expect("landing task");
    }
    for (task, _) in &d.closing.rows {
        tasks.insert(*task).expect("closer task");
    }
    for (_, row) in &d.tiers {
        if let Some(task) = row.task {
            tasks.insert(task).expect("tier run task");
        }
    }
    tasks
}

pub(crate) fn refused(d: &mut Domain, task: u64, why: ReportRefusal) {
    if d.wait_reports.refusal.is_none() {
        d.wait_reports.refusal = Some((task, why));
    }
}

/// Save a changed row first; report from its committed state at the end of the step.
pub(crate) fn changed(d: &mut Domain, task: u64) {
    d.wait_reports.changed(task);
}

/// The root's pending dependencies and live pushing child may outlive the gather.
pub(crate) fn change_standing(
    d: &mut Domain,
    task: u64,
    dependencies: &[temper_engine_domain_forge_change::Pending],
    agent_live: bool,
) {
    if !d.changes.contains_key(&task) {
        return;
    }
    let mut things = List::with_capacity(if dependencies.is_empty() { 0 } else { change::THINGS });
    for dependency in dependencies {
        things
            .push(change::thing(temper_client_protocol_wire::waits::THING_TASK, dependency.task))
            .expect("at most four dependencies named");
        if things.room() == 0 {
            break;
        }
    }
    let mut seen = match d.wait_reports.changes.remove(&task) {
        Some(seen) => seen,
        None => change::Observed::empty(),
    };
    seen.dependencies = things;
    seen.agent_live = agent_live;
    keep_change(d, task, seen);
}

pub(crate) fn change_policy(
    d: &mut Domain,
    row: &crate::ChangeRow,
    decision: &temper_engine_domain_forge_change::Decision,
    execution: bool,
) {
    let mut seen = match d.wait_reports.changes.remove(&row.task) {
        Some(seen) => seen,
        None => change::Observed::empty(),
    };
    seen.policy = change::observe_policy(row, decision, execution);
    keep_change(d, row.task, seen);
}

pub(crate) fn live_change_step(d: &Domain, row: &crate::ChangeRow) -> Option<u32> {
    change::live_step(d, row)
}

pub(crate) fn timed_change(d: &Domain, env: &Env<Limits>, row: &crate::ChangeRow) -> Option<Reported> {
    let phase = change::live_step(d, row)?;
    let wait = change::own_wait(d, env, row, phase)?;
    // Step figures account for outages from their unchanged origin.
    if wait.kind == WaitKind::Step
        && let ReportedBound::At { then, .. } = wait.bound
        && !(phase == code::CHANGE_RED || (phase == code::CHANGE_LANDED && then == AtBound::Hold))
        && change::forming_bound(&wait).is_none()
    {
        return Some(wait);
    }
    None
}

/// A step figure keeps its stored origin; only the clock is floored at the start.
pub(crate) fn figure_bound(
    d: &Domain,
    row: &crate::ChangeRow,
    since: Wall,
    figure: skein_lib::Duration,
) -> Option<Wall> {
    outage::wall_bound(d, row.repository.forge, since.max(d.restore_started.unwrap_or(since)), figure)
}

pub(crate) fn forming_deadline(d: &Domain) -> Option<Wall> {
    let mut next: Option<Wall> = None;
    for (_, at) in &d.wait_reports.forming_due {
        next = Some(match next {
            Some(prior) => prior.min(*at),
            None => *at,
        });
    }
    next
}

// A refusal arrives between change steps, and a ready change has no wake of its own.
pub(crate) fn fire_forming(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if d.wait_reports.forming_due.is_empty() {
        return;
    }
    let mut due = List::with_capacity(d.wait_reports.forming_due.len());
    for (task, at) in &d.wait_reports.forming_due {
        if *at <= env.wall {
            due.push(*task).expect("one deadline per waiting change");
        }
    }
    for task in due.into_boxed() {
        d.wait_reports.forming_due.remove(&task);
        // A train can form or acquire another blocker before its timer fires.
        let waits = change::waits(d, env, task);
        if let Some(wait) = waits.as_slice().first()
            && let Some(at) = change::forming_bound(wait)
            && at <= env.wall
        {
            crate::domain::hold_refused_train(d, env, task, out);
        }
        changed(d, task);
    }
}

pub(crate) fn move_stall(d: &mut Domain, task: u64, prior: Wall, moved: Wall) {
    if let Some(seen) = d.wait_reports.changes.get_mut(&task)
        && let Some(change::PolicyWait::PlainChecking { since }) = &mut seen.policy
        && *since == prior
    {
        *since = moved;
    }
}

fn keep_change(d: &mut Domain, task: u64, seen: change::Observed) {
    if !seen.is_empty() {
        d.wait_reports.changes.insert(task, seen).expect("observations of bounded changes");
    }
}

pub(crate) fn change_dependencies_met(d: &mut Domain, task: u64) {
    if let Some(mut seen) = d.wait_reports.changes.remove(&task) {
        seen.dependencies = List::with_capacity(0);
        seen.policy = None;
        keep_change(d, task, seen);
    }
    changed(d, task);
}

pub(crate) fn change_agent_ended(d: &mut Domain, task: u64) {
    if let Some(mut seen) = d.wait_reports.changes.remove(&task) {
        seen.agent_live = false;
        seen.policy = None;
        keep_change(d, task, seen);
    }
    changed(d, task);
}

pub(crate) fn change_forge(d: &mut Domain, forge: u16) {
    for (task, row) in &d.changes {
        if row.repository.forge == forge {
            d.wait_reports.changed(*task);
        }
    }
}

/// Recompute the affected procedures' reports at the usual end-of-step flush.
pub(crate) fn outage_edge(d: &mut Domain, forge: u16) {
    for (_, row) in &d.follow_rows {
        if row.source.forge == forge
            && row.stopped.is_none()
            && let Some(task) = row.task
        {
            d.wait_reports.changed(task);
        }
    }
    for (task, row) in &d.changes {
        if row.repository.forge == forge && standalone_live(d, *task) {
            d.wait_reports.changed(*task);
        }
    }
    for (task, row) in &d.landing.rows {
        if !standalone_live(d, *task) {
            continue;
        }
        for member in &row.landing.members {
            if member.repository.forge == forge {
                d.wait_reports.changed(*task);
                break;
            }
        }
    }
    for (task, progress) in &d.closing.progress {
        if standalone_live(d, *task)
            && let Some(wait) = &progress.wait
            && wait.forge() == Some(forge)
        {
            d.wait_reports.changed(*task);
        }
    }
    for (_, row) in &d.tiers {
        if row.repository.forge == forge
            && let Some(task) = row.task
        {
            d.wait_reports.changed(task);
        }
    }
    for (task, project) in &d.closing.projects {
        if standalone_live(d, *task)
            && let Some(home) = d.home(*project)
            && home.provider.forge == forge
        {
            d.wait_reports.changed(*task);
        }
    }
}

pub(crate) fn forget(d: &mut Domain, task: u64) {
    d.wait_reports.last.remove(&task);
    d.wait_reports.forming_waiters.remove(&task);
    d.wait_reports.forming_due.remove(&task);
    d.wait_reports.dirty.remove(&task);
    d.wait_reports.changes.remove(&task);
    d.wait_reports.follows.remove(&task);
    for waiter in [room::Waiter::Change(task), room::Waiter::Landing(task), room::Waiter::Release(task)] {
        d.room.places.remove(&waiter);
    }
}

pub(crate) fn begin_catch_up(d: &mut Domain, started: Wall) {
    d.wait_reports.catch_up_at = Some(started);
}

fn catch_up(d: &mut Domain, env: &Env<Limits>, started: Wall, out: &mut Queue<Request>) {
    // Copy topics are durable too. A chat reports only when it holds its topic.
    for &task in &d.copy_tasks() {
        report_copy(d, task, out);
    }
    if let Some(tasks) = d.wait_reports.catch_up_tasks.take() {
        for task in &tasks {
            room::observe(d, *task, started);
            publish(d, env, *task, true, out);
        }
    } else {
        for task in &procedures(d) {
            if standalone_live(d, *task) {
                room::observe(d, *task, started);
                publish(d, env, *task, true, out);
            }
        }
    }
}

fn standalone_live(d: &Domain, task: u64) -> bool {
    if d.releases.contains_key(&task) {
        return true;
    }
    if let Some(row) = d.changes.get(&task) {
        return row.ending.is_none();
    }
    if let Some(row) = d.landing.rows.get(&task) {
        return match row.landing.phase {
            temper_engine_domain_forge_landing::Phase::Landed
            | temper_engine_domain_forge_landing::Phase::Cancelled => false,
            temper_engine_domain_forge_landing::Phase::Waiting
            | temper_engine_domain_forge_landing::Phase::Preparing
            | temper_engine_domain_forge_landing::Phase::Proving
            | temper_engine_domain_forge_landing::Phase::Proved { .. }
            | temper_engine_domain_forge_landing::Phase::Turn { .. }
            | temper_engine_domain_forge_landing::Phase::Held { .. } => true,
        };
    }
    if let Some(row) = d.closing.rows.get(&task) {
        return !row.done;
    }
    if let Some(row) = d.follow_task(task) {
        return row.stopped.is_none();
    }
    d.tier_task(task).is_some()
}

/// Publish changed room records when a holder settles or its owner ends, without stepping its waiters.
pub(crate) fn flush(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    tier::refresh_blocked(d, env, out);
    if let Some(started) = d.wait_reports.catch_up_at.take() {
        catch_up(d, env, started, out);
    }
    if !d.room.places.is_empty() {
        let holders = room::holders(d);
        if d.wait_reports.holders.as_ref() != Some(&holders) {
            d.wait_reports.holders = Some(holders);
            for (waiter, _) in &d.room.places {
                let task = match waiter {
                    room::Waiter::Change(task)
                    | room::Waiter::Landing(task)
                    | room::Waiter::Release(task)
                    | room::Waiter::Tier(task) => *task,
                    room::Waiter::Making(_) => continue,
                };
                d.wait_reports.dirty.insert(task).expect("one pending report per task");
            }
        }
    }
    refresh_forming_room(d);
    for _ in 0..d.wait_reports.dirty.len() {
        let task = d.wait_reports.dirty.pop_first().expect("counted pending reports");
        report(d, env, task, out);
    }
    room::refresh_deadline(d, &env.limits);
}

fn refresh_forming_room(d: &mut Domain) {
    if d.wait_reports.forming_waiters.is_empty() {
        d.wait_reports.forming_room = None;
        return;
    }
    let holders = d.landing_room_holders();
    let oldest = d.oldest_landing_holder(&holders);
    let room = FormingRoom { holders, oldest };
    if d.wait_reports.forming_room.as_ref() != Some(&room) {
        d.wait_reports.forming_room = Some(room);
        for task in &d.wait_reports.forming_waiters {
            d.wait_reports.dirty.insert(*task).expect("one pending report per task");
        }
    }
}

fn waits_for_landings(waits: &List<Reported>) -> bool {
    use jig_domain_core_vocabulary::waits::WaitObject;
    let Some(wait) = waits.as_slice().first() else { return false };
    match &wait.object {
        WaitObject::Procedure { things, .. } => {
            if let Some(first) = things.as_slice().first() {
                return first.what == temper_client_protocol_wire::waits::THING_LANDINGS;
            }
            false
        }
        WaitObject::Entry { .. }
        | WaitObject::Question { .. }
        | WaitObject::Task(_)
        | WaitObject::Resource { .. }
        | WaitObject::Run(_)
        | WaitObject::News { .. } => false,
    }
}

fn held_answer(step: u32, task: u64, question: u64, dependency: Option<u64>, since: Wall, room_at: Wall) -> Reported {
    let mut things = List::with_capacity(2);
    things.push(change::thing(code::THING_HELD_ANSWER, question)).expect("held answer first");
    let (blocker, bound) = match dependency {
        Some(task) => (change::thing(code::THING_TASK, task), ReportedBound::None(Unbounded::Behind(task))),
        None => (change::thing(code::THING_MESSAGE_ROOM, task), ReportedBound::At { at: room_at, then: AtBound::Hold }),
    };
    things.push(blocker).expect("held answer's blocker second");
    Reported { kind: WaitKind::Step, object: WaitObject::Procedure { step, things }, since, bound }
}

/// Report a chat's own landing wait once its topic belongs to it.
pub(crate) fn report_copy(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    if !d.reports_copy_waits(task) {
        // Jig drops the report when the chat ends. Do not send one to a closing chat.
        d.wait_reports.last.remove(&task);
        return;
    }
    let mut waits = List::with_capacity(1);
    if let Some(copy) = d.copy(task)
        && let Some(link) = copy.change
        && !link.landed
        && let Some(since) = link.wake
    {
        let mut things = List::with_capacity(1);
        things.push(change::thing(code::THING_OFFER, u64::from(link.offer))).expect("one offer");
        waits
            .push(Reported {
                kind: WaitKind::Step,
                object: WaitObject::Procedure { step: code::COPY_LANDING, things },
                since,
                bound: ReportedBound::None(Unbounded::Behind(link.task)),
            })
            .expect("one landing wait");
    }
    replace_report(&mut d.wait_reports, task, waits, false, out);
}

/// Compute the task's replacement report, suppressing an unchanged list.
pub(crate) fn report(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    if d.copy(task).is_some() {
        report_copy(d, task, out);
        return;
    }
    room::observe(d, task, env.wall);
    publish(d, env, task, false, out);
}

fn publish(d: &mut Domain, env: &Env<Limits>, task: u64, force: bool, out: &mut Queue<Request>) {
    // A gathered decision replaces the wait when its handoff settles, not
    // when it first queues. In particular, do not report the expired run again.
    if d.landing_decision_pending(task) || d.change_judgement_pending(task) {
        return;
    }
    let waits = if d.changes.contains_key(&task) {
        change::waits(d, env, task)
    } else if d.landing.rows.contains_key(&task) {
        landing::waits(d, &env.limits, task)
    } else if d.closing.rows.contains_key(&task) {
        closer::waits(d, env, task)
    } else if d.follow_task(task).is_some() {
        follow::waits(d, env, task)
    } else if d.tier_task(task).is_some() {
        tier::report(d, env, task)
    } else {
        List::with_capacity(0)
    };
    if waits_for_landings(&waits) {
        d.wait_reports.forming_waiters.insert(task).expect("one landing room wait per task");
    } else {
        d.wait_reports.forming_waiters.remove(&task);
    }
    if let Some(first) = waits.as_slice().first()
        && let Some(at) = change::forming_bound(first)
    {
        d.wait_reports.forming_due.insert(task, at).expect("one deadline per waiting change");
    } else {
        d.wait_reports.forming_due.remove(&task);
    }
    replace_report(&mut d.wait_reports, task, waits, force, out);
}

fn replace_report(state: &mut State, task: u64, waits: List<Reported>, force: bool, out: &mut Queue<Request>) {
    let same = match state.last.get(&task) {
        Some(last) => last == &waits,
        None => waits.is_empty(),
    };
    if force || !same {
        if waits.is_empty() {
            state.last.remove(&task);
        } else {
            state.last.insert(task, waits.clone()).expect("one report per task");
        }
        out.push(Request::Waits { task, waits });
    }
}

/// The bound's figure, not the amount the clock happened to overshoot it.
pub(crate) fn stalled_words(step: &[u8], figure: skein_lib::Duration, what: &[u8], last: Option<&[u8]>) -> Box<[u8]> {
    let minutes =
        skein_lib::Decimal::of(figure.as_nanos().checked_div(60_000_000_000).expect("nanoseconds per minute"));
    let (separator, answer) = match last {
        Some(answer) => (b"; the last answer: ".as_slice(), answer),
        None => (b"".as_slice(), b"".as_slice()),
    };
    skein_lib::bytes::concat(&[
        b"no progress at ",
        step,
        b" for ",
        minutes.as_bytes(),
        b" minutes: waiting for ",
        what,
        separator,
        answer,
    ])
}

pub(crate) fn step_bound(since: Wall, figure: skein_lib::Duration) -> Wall {
    Wall::from_nanos(since.as_nanos().saturating_add(figure.as_nanos()))
}

pub(crate) fn read_answer(last: Option<skein_forge::api::Error>) -> Box<[u8]> {
    match last {
        Some(error) => crate::effect_words::error_words(error),
        None => Box::from(b"no answer".as_slice()),
    }
}
