//! A gather's clock is separate from policy waits (temper/docs/design/domain/forge/change/stalls.md, 1).
//! A caller waiting on a read behind the record keeps its bound across restart
//! (temper/docs/design/domain/forge/writes.md, 5).
use super::{
    Domain, Env, Limits, PendingStep, Request, change, outage, step_owner, wait_for_forge, waits_for_dependencies,
};
use crate::BehindWait;
use skein_forge::api::Repository;
use skein_lib::{List, Queue, Wall};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Session {
    since: Wall,
    record: RecordWait,
    until: Wall,
    exempt: bool,
    ended: bool,
    started: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum RecordWait {
    None,
    Behind(crate::ReadBehind),
    Readback,
}

impl Session {
    fn new(env: &Env<Limits>, since: Wall) -> Self {
        Self {
            since,
            record: RecordWait::None,
            until: Wall::from_nanos(since.as_nanos().saturating_add(env.limits.change_policy.stall.as_nanos())),
            exempt: false,
            ended: false,
            started: false,
        }
    }

    fn restored(wait: BehindWait) -> Self {
        Self {
            since: wait.since,
            until: wait.until,
            record: RecordWait::Behind(wait.evidence),
            exempt: false,
            ended: false,
            started: true,
        }
    }
}

fn save(d: &mut Domain, task: u64, wait: Option<BehindWait>, out: &mut Queue<Request>) {
    if let Some(row) = d.changes.get_mut(&task)
        && row.behind_wait != wait
    {
        row.behind_wait = wait;
        let saved = row.clone();
        super::save_change_parts(d, out, saved);
    }
}

pub(super) fn forget(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    d.read_sessions.remove(&task);
    save(d, task, None, out);
}

pub(crate) fn restart(d: &mut Domain, env: &Env<Limits>, task: u64, since: Wall, out: &mut Queue<Request>) {
    if let Some(row) = d.changes.get(&task) {
        let mut session = Session::new(env, since.min(env.wall));
        session.exempt = !super::repository_fresh(d, row.repository);
        d.read_sessions.insert(task, session).expect("one clock per change");
        save(d, task, None, out);
    }
}

pub(crate) fn ended(d: &mut Domain, env: &Env<Limits>, task: u64, at: Wall, out: &mut Queue<Request>) {
    let (exempt, started) = match d.read_sessions.get(&task) {
        Some(session) => (session.exempt, session.started),
        None => (false, false),
    };
    restart(d, env, task, at, out);
    if let Some(session) = d.read_sessions.get_mut(&task) {
        session.ended = true;
        session.exempt = exempt;
        session.started = started;
    }
}

pub(crate) fn pause(d: &mut Domain, task: u64) {
    if let Some(session) = d.read_sessions.get_mut(&task) {
        session.exempt = true;
    }
}

pub(super) fn refresh(d: &mut Domain, env: &Env<Limits>, pending: &PendingStep, out: &mut Queue<Request>) {
    let Some(row) = d.changes.get(&pending.task) else { return };
    let fresh = super::repository_fresh(d, row.repository);
    let exempt = !fresh || row.room.is_some() || pending.heard.delegate_live || waits_for_dependencies(row, pending);
    if !d.read_sessions.contains_key(&pending.task) {
        let since =
            if let change::State::Taking { .. } = row.change.state { row.change.since.min(env.wall) } else { env.wall };
        let mut session = match row.behind_wait {
            Some(wait) => Session::restored(wait),
            None => Session::new(env, since),
        };
        session.exempt = !fresh;
        d.read_sessions.insert(pending.task, session).expect("one clock per change");
    }
    let session = d.read_sessions.get_mut(&pending.task).expect("known gather clock");
    let renewed = session.exempt && !exempt && !session.ended;
    if renewed {
        *session = Session::new(env, env.wall);
    }
    session.exempt = exempt;
    session.started = true;
    if !exempt {
        session.ended = false;
    }
    if renewed {
        save(d, pending.task, None, out);
    }
}

pub(super) fn until(d: &Domain, task: u64) -> Option<Wall> {
    let row = d.changes.get(&task)?;
    if d.change_outage(row) || !super::repository_fresh(d, row.repository) {
        return None;
    }
    let session = d.read_sessions.get(&task)?;
    if session.exempt { None } else { Some(session.until) }
}

pub(super) fn since(d: &Domain, task: u64) -> Option<Wall> {
    until(d, task)?;
    Some(d.read_sessions.get(&task)?.since)
}

pub(super) fn behind(d: &mut Domain, task: u64, evidence: crate::ReadBehind, out: &mut Queue<Request>) {
    if let Some(session) = d.read_sessions.get_mut(&task) {
        session.record = RecordWait::Behind(evidence);
        if !session.exempt {
            let wait = BehindWait { since: session.since, until: session.until, evidence };
            save(d, task, Some(wait), out);
        }
    }
}

pub(super) fn last_behind(d: &Domain, task: u64) -> Option<crate::ReadBehind> {
    match d.read_sessions.get(&task)?.record {
        RecordWait::Behind(evidence) => Some(evidence),
        RecordWait::None | RecordWait::Readback => None,
    }
}

pub(super) fn owe_readback(d: &mut Domain, task: u64) {
    if let Some(session) = d.read_sessions.get_mut(&task) {
        session.record = RecordWait::Readback;
    }
}

pub(super) fn readback_owed(d: &Domain, task: u64) -> bool {
    match d.read_sessions.get(&task) {
        Some(session) => session.record == RecordWait::Readback,
        None => false,
    }
}

pub(super) fn started(d: &Domain, task: u64) -> bool {
    if let Some(session) = d.read_sessions.get(&task) { session.started } else { false }
}

/// The active read count is independent of any wait the policy last took.
/// Its origin still names the clock while the forge is away.
pub(crate) fn counting(d: &Domain, task: u64) -> Option<(Wall, Wall)> {
    let session = d.read_sessions.get(&task)?;
    if !session.started || session.exempt || !super::repository_reads::change_fresh(d, task) {
        return None;
    }
    Some((session.since, session.until))
}

pub(super) fn ride_outage(d: &mut Domain, task: u64, start: Wall, end: Wall) {
    if let Some(session) = d.read_sessions.get_mut(&task) {
        session.until = crate::waits::step_bound(session.until, outage::gap(session.since, start, end));
    }
    if let Some(row) = d.changes.get_mut(&task)
        && let Some(wait) = &mut row.behind_wait
    {
        wait.until = crate::waits::step_bound(wait.until, outage::gap(wait.since, start, end));
    }
}

pub(super) fn inspection_bound(d: &Domain, task: u64) -> Option<Wall> {
    if !d.read_sessions.get(&task)?.started {
        return None;
    }
    until(d, task)
}

pub(super) fn deadline(d: &Domain) -> Option<Wall> {
    let mut next: Option<Wall> = None;
    for (task, session) in &d.read_sessions {
        let Some(row) = d.changes.get(task) else { continue };
        if !session.started
            || session.exempt
            || row.frozen()
            || row.room.is_some()
            || d.change_outage(row)
            || !super::repository_fresh(d, row.repository)
        {
            continue;
        }
        if super::matches_held(&row.change.state) && row.change.released.is_none() {
            continue;
        }
        next = Some(match next {
            Some(previous) => previous.min(session.until),
            None => session.until,
        });
    }
    next
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut due = List::with_capacity(env.limits.changes);
    for (task, session) in &d.read_sessions {
        if session.started
            && let Some(until) = until(d, *task)
            && until <= env.wall
        {
            due.push(*task).expect("bounded read clocks");
        }
    }
    for task in due.into_boxed() {
        let Some(row) = d.changes.get(&task) else { continue };
        if row.frozen() {
            d.read_sessions.remove(&task);
            if let Some(owner) = step_owner(d, task) {
                d.steps.remove(&owner);
            }
            continue;
        }
        if super::matches_held(&row.change.state) && row.change.released.is_none() {
            continue;
        }
        if d.change_outage(row) {
            continue;
        }
        if row.room.is_some() {
            pause(d, task);
            continue;
        }
        let Some(owner) = step_owner(d, task) else {
            super::hold_read_session(d, env, task, None, out);
            continue;
        };
        let pending = d.steps.remove(&owner).expect("due gather");
        refresh(d, env, &pending, out);
        let expired = match until(d, task) {
            Some(until) => until <= env.wall,
            None => false,
        };
        if expired {
            outage::forget_read(d, owner);
            wait_for_forge(d, env, &pending, None, out);
        } else {
            d.steps.insert(owner, pending).expect("gather keeps its room");
        }
    }
}

/// Arm a repository's saved read-behind bounds without moving them. Other
/// gathers start counting once that repository's fresh reads are in.
pub(super) fn fresh(d: &mut Domain, env: &Env<Limits>, repository: Repository) {
    for (task, row) in &d.changes {
        if row.repository != repository
            || row.frozen()
            || super::matches_held(&row.change.state) && row.change.released.is_none()
        {
            continue;
        }
        let session = if let Some(wait) = row.behind_wait {
            Session::restored(wait)
        } else if let Some(prior) = d.read_sessions.get(task) {
            let mut session = Session::new(env, env.wall);
            session.started = prior.started;
            session
        } else if let change::State::Taking { .. } = row.change.state {
            Session::new(env, env.wall)
        } else {
            continue;
        };
        d.read_sessions.insert(*task, session).expect("one clock per change");
        d.wait_reports.changed(*task);
    }
}

#[cfg(test)]
pub(crate) fn client_refusals(d: &mut Domain) -> u32 {
    let mut refused = 0_u32;
    while let Some(fact) = d.client.pop_fact() {
        if let skein_forge_client::Fact::Refused = fact {
            refused = refused.saturating_add(1);
        }
    }
    refused
}
