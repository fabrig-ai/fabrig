//! A standing task’s turns (jig/docs/design/domain/tasks/cadence.md, 3).
//! The deadline is a projection; only the last turn in the task row advances the schedule.
use crate::domain::{Domain, record, task_mut};
use crate::{CadenceState, Limits, MessageKind, Phase, Request, TaskRecord, Was, Word};
use skein_lib::{Duration, Env, Queue, Wall};

fn live_state(domain: &Domain, number: u64) -> Option<CadenceState> {
    let task = record(domain, number)?;
    match task.phase {
        Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => task.cadence(),
        Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => None,
    }
}

/// Before its message enters the inbox, the cadence keeps exactly one empty slot.
pub(crate) fn credit(task: &TaskRecord) -> usize {
    if task.cadence().is_none() {
        return 0;
    }
    for word in &task.inbox {
        if let MessageKind::Cadence { .. } = word.kind {
            return 0;
        }
    }
    1
}

fn next(state: CadenceState) -> Option<Wall> {
    let anchor = state.cadence.anchor;
    if state.last_turn < anchor {
        return Some(anchor);
    }
    let period = state.cadence.period.as_nanos();
    let last = state.last_turn.as_nanos();
    let phase = last.checked_sub(anchor.as_nanos())?.checked_rem(period)?;
    Some(Wall::from_nanos(last.checked_add(period.checked_sub(phase)?)?))
}

fn reached(state: CadenceState, wall: Wall) -> Option<Wall> {
    let age = wall.as_nanos().checked_sub(state.cadence.anchor.as_nanos())?;
    let phase = age.checked_rem(state.cadence.period.as_nanos())?;
    let latest = Wall::from_nanos(wall.as_nanos().checked_sub(phase)?);
    if latest > state.last_turn { Some(latest) } else { None }
}

pub(crate) fn arm(domain: &mut Domain, env: &Env<Limits>, number: u64) {
    let Some(state) = live_state(domain, number) else { return };
    let Some(turn) = next(state) else {
        domain.cadences.cancel(number);
        return;
    };
    let span = Duration::from_nanos(turn.as_nanos().saturating_sub(env.wall.as_nanos()));
    if let Some(due) = env.now.checked_add(span) {
        assert!(domain.cadences.arm(number, due).is_ok(), "one cadence per live task");
    } else {
        domain.cadences.cancel(number);
    }
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let Some(task) = domain.cadences.expire(env.now) else { return };
    let Some(state) = live_state(domain, task) else { return };
    if let Some(turn) = reached(state, env.wall) {
        out.push(Request::CadenceDue { task, turn });
    } else {
        // If wall time went back, the projected alarm fired before the turn.
        arm(domain, env, task);
    }
}

pub(crate) fn notice(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    turn: Wall,
    word: Word,
    out: &mut Queue<Request>,
) {
    let Some(mut state) = live_state(domain, task) else { return };
    if reached(state, env.wall) != Some(turn) {
        return;
    }
    let prepared = crate::inbox::prepare(domain, &env.limits, task, word, crate::inbox::Admission::Merged)
        .expect("a numbered cadence notice has its own merged inbox slot");
    state.last_turn = turn;
    task_mut(domain, task).expect("standing task live").record.agent_mut().expect("standing agent").cadence =
        Some(state);
    crate::subscriptions::keep_hint(domain, env, task, prepared, None, out);
    arm(domain, env, task);
}
