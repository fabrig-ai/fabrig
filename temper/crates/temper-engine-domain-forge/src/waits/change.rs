//! The waits of a change (temper/docs/design/domain/forge/waits.md, 4).
use crate::domain::{connection_wait, first_in_queue, outage, read_session};
use crate::{ChangeRow, Domain, Limits, room};
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, Unbounded, WaitKind, WaitObject};
use skein_lib::{Duration, Env, List, Map, Wall};
use temper_client_protocol_wire::waits as code;
use temper_engine_domain_forge_change::{self as change, State, Way};

pub(super) const THINGS: u32 = 4;

#[derive(Debug, Hash)]
pub(super) struct Observed {
    pub(super) dependencies: List<Thing>,
    pub(super) agent_live: bool,
    pub(super) policy: Option<PolicyWait>,
}

impl Observed {
    pub(super) fn empty() -> Self {
        Self { dependencies: List::with_capacity(0), agent_live: false, policy: None }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.dependencies.is_empty() && !self.agent_live && self.policy.is_none()
    }
}

/// Where a completed step's wait differs from the bound normally inferred from its state.
#[derive(Clone, Copy, Debug, Hash)]
pub(super) enum PolicyWait {
    Quiet { phase: u32, since: Wall },
    PlainChecking { since: Wall },
}

pub(super) fn observe_policy(row: &ChangeRow, decision: &change::Decision, execution: bool) -> Option<PolicyWait> {
    if let change::Decision::Wait { until } = decision {
        let since = row.change.since;
        if until.is_none() {
            return Some(PolicyWait::Quiet { phase: step(&row.change.state)?, since });
        }
        if !execution && let State::Checking { .. } = row.change.state {
            return Some(PolicyWait::PlainChecking { since });
        }
    }
    None
}

pub(super) fn waits(d: &Domain, env: &Env<Limits>, task: u64) -> List<Reported> {
    let Some(row) = d.changes.get(&task) else { return List::with_capacity(0) };
    let Some(phase) = answer_step(row) else { return List::with_capacity(0) };
    // Release cleanup keeps its bound in the top; it is not a change wait.
    if d.releases.contains_key(&task) {
        return List::with_capacity(0);
    }
    let mut waits = held_answers(d, env, row, phase);
    if waits.is_empty()
        && let Some(wait) = waited(d, env, row)
    {
        waits.push(wait).expect("one change wait");
    }
    waits
}

pub(super) fn answer_step(row: &ChangeRow) -> Option<u32> {
    if row.ending.is_some() { None } else { step(&row.change.state) }
}

fn held_answers(d: &Domain, env: &Env<Limits>, row: &ChangeRow, phase: u32) -> List<Reported> {
    const REPORTS: u32 = 4;
    let mut ordered = Map::with_capacity(u32::try_from(row.questions.open.len()).expect("bounded open questions"));
    for open in &row.questions.open {
        match open.stands {
            change::Stands::Held { question, blocked: Some(blocked), .. } => {
                // The ordinal keeps separate records even when a legacy question is zero.
                let key = (blocked.since, question, ordered.len());
                let _prior = ordered.insert(key, blocked.dependency).expect("one key per open question");
            }
            change::Stands::Held { blocked: None, .. } | change::Stands::Taken | change::Stands::Asked => {}
        }
    }
    let mut waits = List::with_capacity(REPORTS);
    for ((since, question, _), dependency) in &ordered {
        let at = super::relay_answer::bound(d, *since, row.change.since, env.limits.waits.step);
        waits
            .push(super::held_answer(phase, row.task, *question, *dependency, *since, at))
            .expect("at most four held answers");
        if waits.room() == 0 {
            break;
        }
    }
    waits
}

fn waited(d: &Domain, env: &Env<Limits>, row: &ChangeRow) -> Option<Reported> {
    let phase = answer_step(row)?;
    if let Some(wait) = owner_sign_off(d, row, phase) {
        return Some(wait);
    }
    let phase = live_step(d, row)?;
    let forge = row.repository.forge;
    if let Some(since) = d.change_waiting_for_fresh(row) {
        if let Some(wait) = outage::behind(d, forge, phase, since) {
            return Some(wait);
        }
        let mut things = List::with_capacity(1);
        things.push(thing(code::THING_FRESH_READS, u64::from(forge))).expect("one forge");
        return Some(at(phase, things, since, d.fresh_change_bound(row, since), AtBound::Hold));
    }
    let wait = own_wait(d, env, row, phase)?;
    if let ReportedBound::At { then, .. } = wait.bound {
        if wait.kind == WaitKind::Step
            && then == AtBound::Hold
            && let Some(local) = connection_wait::since(d, row.task)
        {
            let start = match outage::since(d, forge) {
                Some((_, start)) => start.min(local),
                None => local,
            };
            return Some(outage::behind_since(forge, phase, wait.since.max(start)));
        }
        return outage::behind(d, forge, phase, wait.since).or(Some(wait));
    }
    Some(wait)
}

pub(super) fn live_step(d: &Domain, row: &ChangeRow) -> Option<u32> {
    let phase = step(&row.change.state)?;
    let observed = d.wait_reports.changes.get(&row.task);
    if delegate_live(row, observed) || !d.repositories.contains_key(&row.repository) {
        return None;
    }
    // Release cleanup keeps its bound in the top; it is not a change wait.
    if row.ending.is_some() || d.releases.contains_key(&row.task) {
        return None;
    }
    Some(phase)
}

pub(super) fn own_wait(d: &Domain, env: &Env<Limits>, row: &ChangeRow, phase: u32) -> Option<Reported> {
    if let Some(wait) = owner_sign_off(d, row, phase) {
        return Some(wait);
    }
    if let Some(wait) = goal_acceptance(d, row, phase) {
        return Some(wait);
    }
    if let Some(wait) = room::waited(d, &env.limits, row.task, phase) {
        return Some(wait);
    }
    if let State::Landed { since, .. } = row.change.state {
        return verification_wait(d, env, row, phase, since);
    }
    let since = row.change.since;
    let observed = d.wait_reports.changes.get(&row.task);
    if let State::Producing { .. } = row.change.state
        && let Some(facts) = observed
        && let Some(dependency) = facts.dependencies.as_slice().first()
    {
        return Some(record(
            phase,
            facts.dependencies.clone(),
            since,
            ReportedBound::None(Unbounded::Behind(dependency.number)),
        ));
    }
    if let Some(wait) = sign_off(d, row, phase) {
        return Some(wait);
    }
    if d.change_landing_withheld(row) {
        return Some(unbounded(phase, since, None, Unbounded::OperatorHold));
    }
    Some(step_wait(d, env, row, phase, observed))
}

fn delegate_live(row: &ChangeRow, observed: Option<&Observed>) -> bool {
    if let Some(facts) = observed
        && facts.agent_live
    {
        return true;
    }
    let Some(_) = row.delegate else { return false };
    match row.delegate_status {
        change::Status::Unknown | change::Status::Pending => true,
        change::Status::Passed | change::Status::Failed => false,
    }
}

fn goal_acceptance(d: &Domain, row: &ChangeRow, phase: u32) -> Option<Reported> {
    if phase != code::CHANGE_CHECKING
        && phase != code::CHANGE_GATING
        && phase != code::CHANGE_READY
        && phase != code::CHANGE_QUEUED
        && phase != code::CHANGE_FIRST
    {
        return None;
    }
    let head = row.change.last_head?;
    d.acceptance_wait(row, Some(head))?;
    let mut things = List::with_capacity(1);
    things.push(thing(code::THING_GOAL_ACCEPTANCE, code::head_prefix(&head))).expect("one acceptance head");
    Some(record(phase, things, row.change.since, ReportedBound::None(Unbounded::NoDeadline)))
}

fn owner_sign_off(d: &Domain, row: &ChangeRow, step: u32) -> Option<Reported> {
    let ask = row.owner_ask?;
    if row.frozen() || row.change.last_head != Some(ask.head) {
        return None;
    }
    let project = d.repository(row.repository)?.project;
    let mut things = List::with_capacity(2);
    things.push(thing(code::THING_OWNER_SIGN_OFF, u64::from(project))).expect("one owners' sign-off");
    things.push(thing(code::THING_TASK, ask.task)).expect("one owner ask");
    Some(sign_off_wait(step, things, ask.since))
}

fn sign_off(d: &Domain, row: &ChangeRow, step: u32) -> Option<Reported> {
    row.pull?;
    let at_gating = row.change.way == Way::Turn && step == code::CHANGE_GATING;
    let owner_short = (at_gating || row.change.way == Way::Queue) && d.temper_dir_owner_short(row);
    let since = if at_gating && owner_short {
        row.change.since
    } else if crate::domain::in_queue(&row.change.state) || step == code::CHANGE_READY || step == code::CHANGE_LANDING {
        row.change.ready_since?
    } else {
        return None;
    };
    let short = d.short_approvals(row);
    let first = short.first();
    if first.is_none() && !owner_short {
        return None;
    }
    let mut things = List::with_capacity(THINGS);
    if let Some(first) = first {
        things.push(thing(code::THING_RULE, u64::from(first.rule))).expect("one rule");
    }
    let mut owner_role = if owner_short {
        let project = d.repository(row.repository)?.project;
        things.push(thing(code::THING_OWNER_SIGN_OFF, u64::from(project))).expect("one owners' sign-off");
        Some(thing(code::THING_ROLE, u64::from(jig_domain_core_vocabulary::people::Role::Owner.number())))
    } else {
        None
    };
    if let Some(first) = first {
        for approval in &short {
            if things.room() == 0 {
                break;
            }
            if approval.scope == first.scope && approval.rule == first.rule {
                let role = thing(code::THING_ROLE, u64::from(approval.role));
                if owner_role == Some(role) {
                    owner_role = None;
                }
                // Leave room to name the owner even when the rule has more roles than fit.
                if !things.as_slice().contains(&role) && (things.room() > 1 || owner_role.is_none()) {
                    things.push(role).expect("roles fit the report");
                }
            }
        }
    }
    if let Some(role) = owner_role {
        things.push(role).expect("reserved room for the owner role");
    }
    Some(sign_off_wait(step, things, since))
}

fn sign_off_wait(step: u32, things: List<Thing>, since: Wall) -> Reported {
    Reported {
        kind: WaitKind::SignOff,
        object: WaitObject::Procedure { step, things },
        since,
        bound: ReportedBound::Figure(AtBound::Overdue),
    }
}

fn verification_wait(d: &Domain, env: &Env<Limits>, row: &ChangeRow, step: u32, since: Wall) -> Option<Reported> {
    let (bound, wait) = d.change_verification_settings(row);
    if wait == change::Wait::Landed {
        return None;
    }
    match d.change_verification(row.task) {
        change::Verification::Verifying => {
            Some(at(step, step_things(row, None), since, after(since, bound), AtBound::GiveUp))
        }
        change::Verification::Red => {
            Some(figure_wait(d, row, step, List::with_capacity(0), since, env.limits.waits.step))
        }
        change::Verification::Unfollowed | change::Verification::Cleared => None,
    }
}

fn step_wait(d: &Domain, env: &Env<Limits>, row: &ChangeRow, phase: u32, observed: Option<&Observed>) -> Reported {
    let since = row.change.since;
    let clock = execution_clock(row);
    if let Some((start, end)) = read_session::counting(d, row.task) {
        return at(phase, step_things(row, clock), start, end, AtBound::Hold);
    }
    let policy = match observed {
        Some(facts) => facts.policy,
        None => None,
    };
    let (quiet, plain) = match policy {
        Some(PolicyWait::Quiet { phase: at, since: start }) => (at == phase && start == since, false),
        Some(PolicyWait::PlainChecking { since: start }) => (false, start == since),
        None => (false, false),
    };
    if row.direct
        && let State::First { .. } = row.change.state
    {
        return unbounded(phase, since, None, Unbounded::Standing);
    }
    if let State::Queued { .. } = row.change.state {
        let first = first_in_queue(d, row, env.wall, &env.limits);
        return behind(phase, since, if first == Some(row.task) { None } else { first });
    }
    if let State::Ready { .. } = row.change.state
        && row.asks.is_empty()
        && row.pending.is_none()
        && let Some(landing) = d.landing_of(row.task)
    {
        return behind(phase, since, Some(landing));
    }
    if crate::landing::waiting(d, row) {
        if let Some(landing) = d.train_holder(row.repository, &row.base) {
            return behind(phase, since, Some(landing));
        }
        let cohort = d.settling_changes(row.repository, &row.base, THINGS);
        if let Some(first) = cohort.first() {
            let mut things = List::with_capacity(THINGS);
            for task in &cohort {
                things.push(thing(code::THING_TASK, *task)).expect("bounded cohort report");
            }
            return record(phase, things, since, ReportedBound::None(Unbounded::Behind(*first)));
        }
        if let Some((refusal, holders)) = d.forming_refusal(row.repository, &row.base) {
            return forming_wait(d, env, row, phase, &refusal.cause, since.max(refusal.since), &holders);
        }
        return behind(phase, since, None);
    }
    if let State::Red { .. } = row.change.state {
        return figure_wait(d, row, phase, List::with_capacity(0), since, env.limits.waits.step);
    }
    if quiet {
        let blocker = if let Some(task) = row.queue_repair
            && let Some(repair) = d.changes.get(&task)
            && !repair.frozen()
        {
            Some(task)
        } else {
            None
        };
        return behind(phase, since, blocker);
    }
    let limits = &env.limits.change_policy;
    let end = if let Some(clock) = clock
        && !plain
    {
        let outage = outage::within_wall(d, row.repository.forge, clock.at, env.wall);
        after(after(clock.at, clock.remaining(clock.at, limits)), outage)
    } else {
        after(since, limits.stall)
    };
    at(phase, step_things(row, clock), since, end, AtBound::Hold)
}

fn forming_wait(
    d: &Domain,
    env: &Env<Limits>,
    row: &ChangeRow,
    step: u32,
    cause: &crate::FormingRefusal,
    since: Wall,
    holders: &[u64],
) -> Reported {
    let mut things = List::with_capacity(THINGS);
    match cause {
        crate::FormingRefusal::Jig { number, retry, .. } => {
            things.push(thing(code::THING_LANDING_MAKE, *number)).expect("one refused make");
            things.push(thing(code::THING_TRAIN_RETRY, retry.as_nanos())).expect("one retry after the make");
            figure_wait(d, row, step, things, since, env.limits.waits.step)
        }
        crate::FormingRefusal::Landings => {
            things.push(thing(code::THING_LANDINGS, u64::from(d.landing.limits.landings))).expect("a table figure");
            for holder in holders {
                if things.room() == 0 {
                    break;
                }
                things.push(thing(code::THING_TASK, *holder)).expect("at most three holders");
            }
            let bound = match d.oldest_landing_holder(holders) {
                Some(holder) => Unbounded::Behind(holder),
                None => Unbounded::NoDeadline,
            };
            Reported {
                kind: WaitKind::Room,
                object: WaitObject::Procedure { step, things },
                since,
                bound: ReportedBound::None(bound),
            }
        }
    }
}

fn figure_wait(d: &Domain, row: &ChangeRow, step: u32, things: List<Thing>, since: Wall, figure: Duration) -> Reported {
    if let Some(until) = super::figure_bound(d, row, since, figure) {
        at(step, things, since, until, AtBound::Hold)
    } else {
        outage::behind(d, row.repository.forge, step, since).expect("only an outage stops the figure")
    }
}

pub(super) fn forming_bound(wait: &Reported) -> Option<Wall> {
    if let ReportedBound::At { at, then: AtBound::Hold } = wait.bound
        && let WaitObject::Procedure { step: code::CHANGE_READY, things } = &wait.object
        && let Some(make) = things.as_slice().first()
        && make.what == code::THING_LANDING_MAKE
    {
        return Some(at);
    }
    None
}

fn execution_clock(row: &ChangeRow) -> Option<change::Clock> {
    if let State::Checking { head } = row.change.state
        && let Some(clock) = row.change.clock
        && clock.head == head
        && clock.since == row.change.since
    {
        return Some(clock);
    }
    None
}

fn step_things(row: &ChangeRow, clock: Option<change::Clock>) -> List<Thing> {
    let mut things = List::with_capacity(3);
    if let Some(number) = row.pending {
        things.push(Thing { what: code::THING_ENTRY, number, owner: Some(row.task) }).expect("one pending entry");
    }
    if let Some(number) = row.pull {
        things.push(thing(code::THING_PULL, number)).expect("one pull request");
    }
    if let Some(clock) = clock
        && clock.run != 0
    {
        things.push(thing(code::THING_RUN, clock.run)).expect("one CI run");
    }
    things
}

pub(super) const fn thing(what: u32, number: u64) -> Thing {
    Thing { what, number, owner: None }
}

fn behind(step: u32, since: Wall, task: Option<u64>) -> Reported {
    let reason = match task {
        Some(task) => Unbounded::Behind(task),
        None => Unbounded::NoDeadline,
    };
    unbounded(step, since, task, reason)
}

fn unbounded(step: u32, since: Wall, task: Option<u64>, reason: Unbounded) -> Reported {
    let mut things = List::with_capacity(1);
    if let Some(task) = task {
        things.push(thing(code::THING_TASK, task)).expect("one blocker");
    }
    record(step, things, since, ReportedBound::None(reason))
}

fn after(since: Wall, duration: Duration) -> Wall {
    Wall::from_nanos(since.as_nanos().saturating_add(duration.as_nanos()))
}

fn at(step: u32, things: List<Thing>, since: Wall, at: Wall, then: AtBound) -> Reported {
    record(step, things, since, ReportedBound::At { at, then })
}

fn record(step: u32, things: List<Thing>, since: Wall, bound: ReportedBound) -> Reported {
    Reported { kind: WaitKind::Step, object: WaitObject::Procedure { step, things }, since, bound }
}

fn step(state: &State) -> Option<u32> {
    let code = match state {
        State::Taking { .. } => code::CHANGE_TAKING,
        State::Producing { .. } => code::CHANGE_PRODUCING,
        State::Opening { .. } => code::CHANGE_OPENING,
        State::Recreating { .. } => code::CHANGE_RECREATING,
        State::Reopening { .. } => code::CHANGE_REOPENING,
        State::Checking { .. } => code::CHANGE_CHECKING,
        State::Gating { .. } => code::CHANGE_GATING,
        State::Ready { .. } => code::CHANGE_READY,
        State::Preparing { .. } => code::CHANGE_PREPARING,
        State::CancellingGates { .. } => code::CHANGE_CANCELLING_GATES,
        State::Queued { .. } => code::CHANGE_QUEUED,
        State::First { .. } => code::CHANGE_FIRST,
        State::Updating { .. } => code::CHANGE_UPDATING,
        State::WaitingProducer { .. } => code::CHANGE_WAITING_PRODUCER,
        State::Resolving { .. } => code::CHANGE_RESOLVING,
        State::Repairing { .. } | State::WaitingCopy { .. } => code::CHANGE_REPAIRING,
        State::Landing { .. } => code::CHANGE_LANDING,
        State::Landed { .. } => code::CHANGE_LANDED,
        State::Red { .. } => code::CHANGE_RED,
        State::Cleared { .. } => code::CHANGE_CLEARED,
        State::Uncleared { .. } => code::CHANGE_UNCLEARED,
        State::Judging { .. } => code::CHANGE_JUDGING,
        State::Held { .. } | State::NoChange { .. } | State::Ended => return None,
    };
    Some(code)
}
