//! Translate a review that cannot judge (temper/docs/design/domain/forge/change/gates.md, 1).
use jig_domain_core_vocabulary::tasks;
use jig_domain_host as host;
use temper_engine_domain_forge::ChangeRow;
use temper_engine_domain_forge_change::{Delegate, GateKind, State};

/// The claimed task must be the current agent gate at the expected head.
#[must_use]
pub fn is_current(row: &ChangeRow, task: u64) -> bool {
    let Some((child, Delegate::Gate { number, head })) = row.delegate else { return false };
    let expected =
        if let State::Judging { target, .. } = &row.change.state { Some(target.prefix) } else { row.change.last_head };
    if child != task || expected != Some(head) || row.change.state == (State::CancellingGates { head }) {
        return false;
    }
    for gate in &row.change.gates {
        if gate.number == number && gate.kind == GateKind::Agent {
            return true;
        }
    }
    false
}

/// End a current review that could not judge; infrastructure failures keep their own end.
#[must_use]
pub fn failed_end(failure: &host::RunFailure, model: Option<&host::ModelFailure>) -> Option<tasks::End> {
    if *failure == host::RunFailure::Model
        && let Some(model) = model
        && model.outage()
    {
        return None;
    }
    Some(tasks::End::Finished {
        result: tasks::TaskResult::Failure { reason: failure_words(failure)?.into() },
        cancel_delegates: false,
    })
}

fn failure_words(failure: &host::RunFailure) -> Option<&'static [u8]> {
    match failure {
        host::RunFailure::Model => Some(b"Review model call failed before giving a verdict"),
        host::RunFailure::Policy => Some(b"Review ended without a verdict"),
        host::RunFailure::Budget => Some(b"Review exhausted its run budget without a verdict"),
        host::RunFailure::Exceeded(_) => Some(b"Review exceeded a model call bound without a verdict"),
        host::RunFailure::Untooled
        | host::RunFailure::Transcript
        | host::RunFailure::Cancelled
        | host::RunFailure::Stale
        | host::RunFailure::Limited { .. }
        | host::RunFailure::Refused { .. } => None,
    }
}
