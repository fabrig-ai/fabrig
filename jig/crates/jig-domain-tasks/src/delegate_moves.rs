//! Procedure delegates' phase changes (jig/docs/design/domain/connectors-procedures.md, 1.8).
use crate::domain::{Domain, Task, record};
use crate::{Party, Phase, Request, Was};
use jig_domain_contract::procedures::Ask;
use skein_lib::{Queue, Set};

#[derive(PartialEq, Eq)]
enum Kind {
    Waiting,
    Active,
    HeldWaiting,
    HeldActive,
    HeldClosing,
    Closing,
    Ended,
}

fn kind(phase: &Phase) -> Kind {
    match phase {
        Phase::Waiting => Kind::Waiting,
        Phase::Active(_) => Kind::Active,
        Phase::Held { was: Was::Waiting, .. } => Kind::HeldWaiting,
        Phase::Held { was: Was::Active(_), .. } => Kind::HeldActive,
        Phase::Held { was: Was::Closing(_), .. } => Kind::HeldClosing,
        Phase::Closing(_) => Kind::Closing,
        Phase::Ended(_) => Kind::Ended,
    }
}

/// The published row is the baseline; no second phase snapshot is needed.
pub(crate) fn moved_requester(task: &Task) -> Option<Party> {
    let requester @ Party::Task(_) = task.record.requester else { return None };
    if let Some(before) = task.published.as_deref()
        && kind(&before.phase) == kind(&task.record.phase)
    {
        return None;
    }
    Some(requester)
}

pub(crate) fn remember(domain: &mut Domain, requester: Party) {
    if let Party::Task(parent) = requester
        && let Some(row) = record(domain, parent)
        && crate::context::procedure_owner(row).is_some()
    {
        domain.delegate_moves.insert(parent).expect("one candidate per procedure requester");
    }
}

pub(crate) fn flush(domain: &mut Domain, was_ready: bool, output_start: u32, out: &mut Queue<Request>) {
    if domain.delegate_moves.is_empty() {
        return;
    }
    let moved = core::mem::replace(&mut domain.delegate_moves, Set::with_capacity(u32::MAX));
    if !was_ready {
        return;
    }
    for &task in &moved {
        let Some(row) = record(domain, task) else { continue };
        let Some(connector) = crate::context::procedure_owner(row) else { continue };
        let Some(context) = domain.task_context(task) else { continue };
        let mut covered = false;
        for request in out.iter().skip(skein_lib::usize_of(output_start)) {
            if let Request::ProcedureNotice { connector: owner, ask } = request
                && *owner == connector
            {
                covered = ask.covers_delegate_moves(&context, covered);
            }
        }
        if !covered {
            out.push(Request::ProcedureNotice { connector, ask: Ask::DelegateMoved { task, context } });
        }
    }
}
