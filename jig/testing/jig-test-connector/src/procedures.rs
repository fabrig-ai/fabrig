//! Durable, level-triggered connector procedures (domain/connectors-procedures.md, section 1).
use alloc::boxed::Box;
use skein_lib::{Env, Queue, Wall};

use crate::domain::Domain;
use crate::{
    Effect, Limits, ProcedureAction, ProcedureResult, ProcedureSignal, ProcedureSpec, ProcedureState, Record, Request,
    StepDecision,
};

#[expect(clippy::manual_find, reason = "step code finds the configured program without a closure")]
fn program(domain: &Domain, number: u16) -> Option<&ProcedureSpec> {
    for spec in &domain.config.procedures {
        if spec.number == number {
            return Some(spec);
        }
    }
    None
}

/// One incoming event merely gives a durable state machine another chance to
/// decide from its state and current facts. The event is never its input data.
#[expect(
    clippy::too_many_arguments,
    reason = "the procedure input carries its authentic project alongside its task and program"
)]
pub(crate) fn step(
    domain: &mut Domain,
    env: &Env<Limits>,
    project: u32,
    task: u64,
    number: u16,
    resource: crate::Path,
    signal: ProcedureSignal,
    out: &mut Queue<Request>,
) {
    let Some(spec) = program(domain, number).cloned() else {
        out.push(Request::Step { task, decision: StepDecision::Hold { reason: 0 } });
        return;
    };
    let new_state = !domain.procedures.contains_key(&task);
    let mut state = if let Some(existing) = domain.procedures.get(&task) {
        if existing.project != project || existing.number != number || existing.resource != resource {
            out.push(Request::Step { task, decision: StepDecision::Hold { reason: 0 } });
            return;
        }
        existing.clone()
    } else {
        if signal != ProcedureSignal::Activate || domain.procedures.len() >= env.limits.procedures {
            return;
        }
        ProcedureState {
            project,
            task,
            number,
            resource,
            index: 0,
            steps: 0,
            awaiting: false,
            deadline: None,
            delegate: None,
            revision: 0,
        }
    };
    let original = state.clone();
    if usize::from(state.index) >= spec.actions.len() {
        return;
    }
    if signal == ProcedureSignal::Cancel {
        state.index = u16::try_from(spec.actions.len()).expect("program length admitted");
        state.awaiting = false;
        save(domain, state, out);
        out.push(Request::Step { task, decision: StepDecision::Finish { result: ProcedureResult::Local { code: 0 } } });
        return;
    }
    if state.awaiting {
        let expected = match spec.actions.get(usize::from(state.index)) {
            Some(ProcedureAction::Effect { .. }) => ProcedureSignal::Settled,
            Some(ProcedureAction::Delegate { .. } | ProcedureAction::Job { .. }) => ProcedureSignal::DelegateDone,
            Some(ProcedureAction::Propose { .. }) => ProcedureSignal::ProposalDone,
            Some(_) | None => return,
        };
        if signal == expected {
            state.awaiting = false;
            state.index = state.index.saturating_add(1);
        } else {
            return;
        }
    }
    if usize::from(state.index) >= spec.actions.len() {
        save_change(domain, state, &original, new_state, out);
        return;
    }
    if state.steps >= spec.max_steps {
        save_change(domain, state, &original, new_state, out);
        out.push(Request::Step { task, decision: StepDecision::Hold { reason: u16::MAX } });
        return;
    }
    if advance_met_waits(domain, &spec, &mut state) {
        save_change(domain, state, &original, new_state, out);
        return;
    }
    let decision = decide(domain, env, task, &spec, &mut state, out);
    if new_state || state != original {
        state.steps = state.steps.saturating_add(1);
        save(domain, state, out);
    }
    out.push(Request::Step { task, decision });
}

fn decide(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    spec: &ProcedureSpec,
    state: &mut ProcedureState,
    out: &mut Queue<Request>,
) -> StepDecision {
    match spec.actions.get(usize::from(state.index)).expect("unfinished program has an action") {
        ProcedureAction::Effect { kind, purpose, target } => {
            let condition = match crate::requirements::current(domain, &state.resource) {
                Some(fact) => fact.state,
                None => None,
            };
            state.awaiting = true;
            StepDecision::Effect(Effect {
                kind: *kind,
                resources: Box::from([state.resource.clone()]),
                purpose: *purpose,
                condition,
                target: *target,
                state: *target,
            })
        }
        ProcedureAction::Delegate { kinds } => {
            state.awaiting = true;
            StepDecision::Delegate { kinds: kinds.clone() }
        }
        ProcedureAction::Job { kind, spec, deadline } => {
            state.awaiting = true;
            StepDecision::Job { kind: *kind, spec: spec.clone(), deadline: *deadline }
        }
        ProcedureAction::Amend { words, priority } => match state.delegate {
            Some(task) => {
                state.awaiting = true;
                StepDecision::Amend {
                    task,
                    revision: if priority.is_some() { 0 } else { state.revision },
                    words: *words,
                    priority: *priority,
                }
            }
            None => StepDecision::Hold { reason: 0 },
        },
        ProcedureAction::Cancel { grace } => match state.delegate {
            Some(task) => {
                state.awaiting = true;
                StepDecision::Cancel { task, grace: *grace }
            }
            None => StepDecision::Hold { reason: 0 },
        },
        ProcedureAction::Message { words } => match state.delegate {
            Some(task) => {
                state.awaiting = true;
                StepDecision::Message { task, words: *words }
            }
            None => StepDecision::Hold { reason: 0 },
        },
        ProcedureAction::Propose { spend } => {
            state.awaiting = true;
            StepDecision::Propose { spend: *spend }
        }
        ProcedureAction::Wait { .. } | ProcedureAction::ReportWait { .. } => {
            let deadline = match state.deadline {
                Some(deadline) => deadline,
                None => Wall::from_nanos(env.wall.as_nanos().saturating_add(spec.stall.as_nanos())),
            };
            state.deadline = Some(deadline);
            if env.wall >= deadline {
                StepDecision::Hold { reason: u16::MAX - 1 }
            } else {
                StepDecision::Wait { deadline }
            }
        }
        ProcedureAction::Stall => StepDecision::Stall,
        ProcedureAction::Hold { reason } => StepDecision::Hold { reason: *reason },
        ProcedureAction::Finish { result } => {
            state.index = state.index.saturating_add(1);
            if let ProcedureResult::Local { code } = result {
                domain.results.insert(task, *code).expect("one result per live procedure");
                out.push(Request::Save { record: Record::Result { task, code: *code } });
            }
            StepDecision::Finish { result: *result }
        }
    }
}

fn advance_met_waits(domain: &Domain, spec: &ProcedureSpec, state: &mut ProcedureState) -> bool {
    // Passing an already-met wait is a state transition, not a new decision.
    while let Some(ProcedureAction::Wait { state: wanted } | ProcedureAction::ReportWait { state: wanted }) =
        spec.actions.get(usize::from(state.index))
    {
        let observed = crate::requirements::current(domain, &state.resource);
        let met = match observed {
            Some(fact) => fact.state == Some(*wanted) && !fact.pending,
            None => false,
        };
        if !met {
            break;
        }
        state.index = state.index.saturating_add(1);
        state.deadline = None;
    }
    usize::from(state.index) >= spec.actions.len()
}

fn save(domain: &mut Domain, state: ProcedureState, out: &mut Queue<Request>) {
    domain.procedures.insert(state.task, state.clone()).expect("procedure capacity checked");
    out.push(Request::Save { record: Record::Procedure(state) });
}

fn save_change(
    domain: &mut Domain,
    state: ProcedureState,
    original: &ProcedureState,
    new_state: bool,
    out: &mut Queue<Request>,
) {
    if new_state || state != *original {
        save(domain, state, out);
    }
}

pub(crate) fn reported_wait(domain: &Domain, task: u64) -> Option<crate::StepWait> {
    let state = domain.procedures.get(&task)?;
    let at = state.deadline?;
    let spec = program(domain, state.number)?;
    let ProcedureAction::ReportWait { .. } = spec.actions.get(usize::from(state.index))? else { return None };
    // The wait arm counts the fixed stall from its entry. Read the same
    // episode from the stored clock, not the wall time of this catch-up.
    let since = Wall::from_nanos(at.as_nanos().saturating_sub(spec.stall.as_nanos()));
    Some(crate::StepWait { step: u32::from(state.index), since, at })
}

pub(crate) fn next_deadline(domain: &Domain) -> Option<Wall> {
    let mut first = None;
    for (_, state) in &domain.procedures {
        if let Some(deadline) = state.deadline
            && match first {
                Some(current) => deadline < current,
                None => true,
            }
        {
            first = Some(deadline);
        }
    }
    first
}

/// Settle a checked effect without starting another step inside this one.
pub(crate) fn effect_decided(domain: &mut Domain, task: u64, made: bool, out: &mut Queue<Request>) {
    match domain.procedures.get(&task) {
        Some(state) if state.awaiting => {
            let mut state = state.clone();
            state.awaiting = false;
            if made {
                state.index = state.index.checked_add(1).expect("bounded procedure actions");
            }
            save(domain, state, out);
        }
        Some(_) | None => {}
    }
}

pub(crate) fn made(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    child: Option<u64>,
    revisions: Box<[(u64, u64)]>,
    out: &mut Queue<Request>,
) {
    if revisions.len() > skein_lib::length::usize_of(env.limits.tasks) {
        return;
    }
    if let Some(state) = domain.procedures.get(&task) {
        let mut state = state.clone();
        if let Some(child) = child {
            state.delegate = Some(child);
        }
        for &(number, revision) in &revisions {
            if state.delegate == Some(number) {
                state.revision = revision;
            }
        }
        let advances = match program(domain, state.number) {
            Some(spec) => match spec.actions.get(usize::from(state.index)) {
                Some(
                    ProcedureAction::Delegate { .. }
                    | ProcedureAction::Job { .. }
                    | ProcedureAction::Amend { .. }
                    | ProcedureAction::Cancel { .. }
                    | ProcedureAction::Message { .. },
                ) => true,
                Some(
                    ProcedureAction::Effect { .. }
                    | ProcedureAction::Propose { .. }
                    | ProcedureAction::Wait { .. }
                    | ProcedureAction::ReportWait { .. }
                    | ProcedureAction::Stall
                    | ProcedureAction::Hold { .. }
                    | ProcedureAction::Finish { .. },
                )
                | None => false,
            },
            None => false,
        };
        if state.awaiting && advances {
            state.awaiting = false;
            state.index = state.index.saturating_add(1);
        }
        save(domain, state, out);
    }
    if domain.delegate_outcomes.contains_key(&task) || domain.delegate_outcomes.len() < env.limits.tasks {
        domain.delegate_outcomes.insert(task, (step, child, revisions.clone())).expect("outcome capacity checked");
        out.push(Request::Save { record: Record::ProcedureDelegateOutcome { task, step, child, revisions } });
    } else {
        out.push(Request::Refused { task });
    }
}

pub(crate) fn refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    why: crate::StepRejected,
    out: &mut Queue<Request>,
) {
    let revisions: Box<[(u64, u64)]> = if let Some(state) = domain.procedures.get(&task) {
        let mut state = state.clone();
        state.awaiting = false;
        let revisions: Box<[(u64, u64)]> = match (&why, state.delegate) {
            (crate::StepRejected::Moved { revision }, Some(child)) => {
                state.revision = *revision;
                Box::new([(child, *revision)])
            }
            _ => Box::new([]),
        };
        save(domain, state, out);
        revisions
    } else {
        match (&why, domain.delegate_outcomes.get(&task)) {
            (crate::StepRejected::Moved { revision }, Some((_, Some(child), _))) => Box::new([(*child, *revision)]),
            _ => Box::new([]),
        }
    };
    made(domain, env, task, step, None, revisions, out);
    if let crate::StepRejected::Moved { .. } = why
        && let Some(state) = domain.procedures.get(&task).cloned()
    {
        self::step(domain, env, state.project, task, state.number, state.resource, ProcedureSignal::Message, out);
    }
}
