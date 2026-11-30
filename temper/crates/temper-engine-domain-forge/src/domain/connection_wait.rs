//! A change waits for access without holding, polling or spending its stall
//! (temper/docs/design/domain/forge/adoption-connection.md, 1). Wait starts are volatile;
//! the connector's change limit bounds one per change.
use super::{Domain, Env, Limits, Request, branch_due, change, emit};
use crate::Connection;
use alloc::boxed::Box;
use skein_lib::{List, Map, Queue, Wall};

#[derive(Debug, Hash)]
pub(super) struct Wait {
    pub(super) since: Wall,
    through: Wall,
}

pub(crate) fn since(d: &Domain, task: u64) -> Option<Wall> {
    Some(d.change_connections.as_ref()?.get(&task)?.since)
}

pub(super) fn contains(d: &Domain, task: u64) -> bool {
    since(d, task).is_some()
}

pub(super) fn take(d: &mut Domain, task: u64) -> Option<Wait> {
    let waiting = d.change_connections.as_mut()?;
    let start = waiting.remove(&task);
    if waiting.is_empty() {
        d.change_connections = None;
    }
    start
}

pub(super) fn retire(d: &mut Domain, forge: u16) {
    let Some(waits) = &d.change_connections else { return };
    let mut tasks = List::with_capacity(waits.len());
    for (task, _) in waits.as_ref() {
        if let Some(row) = d.changes.get(task)
            && row.repository.forge == forge
        {
            tasks.push(*task).expect("bounded connection waits");
        }
    }
    for task in tasks.into_boxed() {
        take(d, task);
    }
}

pub(super) fn waiting(d: &Domain, task: u64, forge: u16) -> bool {
    if contains(d, task) {
        return true;
    }
    disconnected(&d.connection(forge))
}

pub(crate) fn disconnected(connection: &Connection) -> bool {
    match connection {
        Connection::Connected { .. } | Connection::Connecting => false,
        Connection::NotConnected
        | Connection::NotSetUp
        | Connection::SettingUp { .. }
        | Connection::SetUpFailed { .. }
        | Connection::Stopped { .. } => true,
    }
}

pub(super) fn wait(d: &mut Domain, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    // Passive restored owners allocate no wait bookkeeping.
    if d.change_connections.is_none() {
        d.change_connections = Some(Box::new(Map::with_capacity(env.limits.changes)));
    }
    // Only a caller refused while Connecting may lack a forge-wide outage.
    let repository = d.changes.get(&task).expect("waiting change").repository;
    let forge = repository.forge;
    if d.repositories.contains_key(&repository) {
        super::outage::not_connected(d, env, forge);
    }
    let start = match super::outage::since(d, forge) {
        Some((_, start)) => start,
        None => env.wall,
    };
    let waiting = d.change_connections.as_mut().expect("active connection waits");
    if !waiting.contains_key(&task) {
        waiting.insert(task, Wait { since: start, through: start }).expect("one connection wait per bounded change");
    }
    crate::waits::changed(d, task);
    d.change_due.remove(&task);
    emit(
        out,
        Request::ChangeDecision {
            task,
            decision: change::Decision::Wait { until: None },
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        },
    );
}

/// Account for the forge outage and any uncounted connection wait before it.
/// A parked change still waits for Connected after this outage ends.
pub(super) fn through_outage(d: &mut Domain, task: u64, start: Wall, end: Wall) -> Wall {
    let Some(waiting) = &mut d.change_connections else { return start };
    let Some(wait) = waiting.get_mut(&task) else { return start };
    let from = wait.through.min(start);
    wait.through = end;
    from
}

pub(super) fn connected(d: &mut Domain, env: &Env<Limits>, forge: u16, out: &mut Queue<Request>) {
    let Some(waits) = &d.change_connections else { return };
    let mut waiting = List::with_capacity(waits.len());
    for (task, _) in waits.as_ref() {
        if let Some(row) = d.changes.get(task)
            && row.repository.forge == forge
        {
            waiting.push(*task).expect("bounded connection waits");
        }
    }
    for task in waiting.into_boxed() {
        let wait = take(d, task).expect("collected connection wait");
        let row = d.changes.get(&task).expect("waiting change");
        if row.frozen() {
            continue;
        }
        super::resume_change_after_outage(d, env, task, wait.through, out);
        branch_due(d, task);
        d.procedure_wakes.insert(task, true).expect("one wake per bounded change");
    }
}
