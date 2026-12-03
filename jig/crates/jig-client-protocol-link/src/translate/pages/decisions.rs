//! Whole pages and single documents (protocol/client/wire.md, 1, and protocol/client/README.md, 4).
use super::{
    Limits, List, Reader, Wall, authority_fields, c, opaque, specification_fields, task_contract_document_fields,
    text_at, too_large, w,
};
use jig_client_protocol_wire::Record as _;

pub(crate) fn goal_holding_fields(value: &w::GoalHolding, limits: &Limits) -> Result<c::GoalHolding, w::Problem> {
    Ok(match value {
        w::GoalHolding::Write(row) => {
            if row.path.len() > limits.client().segments {
                return Err(too_large());
            }
            let mut list0 = List::with_capacity(row.path.len());
            for item in &row.path {
                list0.push(opaque(item, limits)?).expect("reserved supplied list");
            }
            c::GoalHolding::Write { connector: row.connector, path: list0, kind: row.kind }
        }
        w::GoalHolding::Slot(row) => {
            if row.path.len() > limits.client().segments {
                return Err(too_large());
            }
            let mut list0 = List::with_capacity(row.path.len());
            for item in &row.path {
                list0.push(opaque(item, limits)?).expect("reserved supplied list");
            }
            c::GoalHolding::Slot { connector: row.connector, path: list0, kind: row.kind }
        }
    })
}

pub(crate) fn goal_holding_piece(
    bytes: &[u8],
    limits: &Limits,
    bound: u32,
) -> Result<List<c::GoalHolding>, w::Problem> {
    let mut reader = Reader::new(bytes);
    let mut rows = List::with_capacity(bound);
    let mut sum = 0_u64;
    for _ in 0..=bound {
        let Some(item) = crate::translate::next_piece(&mut reader, &mut sum, limits)? else { return Ok(rows) };
        let row = w::GoalHolding::decode(limits.wire(), &mut Reader::new(&item))?;
        let row = goal_holding_fields(&row, limits)?;
        if rows.push(row).is_err() {
            return Err(too_large());
        }
    }
    Err(too_large())
}

pub(crate) fn person_proposal_goal_fields(
    value: &w::PersonProposalGoal,
    limits: &Limits,
) -> Result<c::PersonProposalGoal, w::Problem> {
    if value.dependencies.len() > limits.client().rows {
        return Err(too_large());
    }
    let mut list0 = List::with_capacity(value.dependencies.len());
    for item in &value.dependencies {
        list0.push(*item).expect("reserved supplied list");
    }
    let opt1 = match &value.tracked {
        Some(item) => Some(*item),
        None => None,
    };
    Ok(c::PersonProposalGoal {
        number: value.number,
        project: value.project,
        executor: crate::translate::facts::executor(&value.executor),
        spec: specification_fields(&value.spec, limits)?,
        contract: task_contract_document_fields(&value.contract, limits)?,
        authority: authority_fields(&value.authority, limits)?,
        numbers: crate::translate::facts::numbers(&value.numbers),
        funder: crate::translate::facts::funder(&value.funder),
        dependencies: list0,
        holdings: goal_holding_piece(&value.holdings, limits, limits.client().rows)?,
        wake: crate::translate::facts::wake_policy(&value.wake),
        tracked: opt1,
    })
}

pub(crate) fn person_proposal_state_fields(
    value: &w::PersonProposalState,
    limits: &Limits,
) -> Result<c::PersonProposalState, w::Problem> {
    Ok(match value {
        w::PersonProposalState::Pending(row) => c::PersonProposalState::Pending { since: Wall::from_nanos(row.since) },
        w::PersonProposalState::Accepted(row) => {
            c::PersonProposalState::Accepted { by: crate::translate::facts::requester(&row.by) }
        }
        w::PersonProposalState::Rejected(row) => c::PersonProposalState::Rejected {
            by: crate::translate::facts::requester(&row.by),
            reason: text_at(&row.reason, limits.receiving().person_proposal_state_rejected_reason)?,
            message: row.message,
            at: Wall::from_nanos(row.at),
        },
    })
}

pub(crate) fn escalation_decision_fields(
    value: &w::EscalationDecision,
    limits: &Limits,
) -> Result<c::EscalationDecision, w::Problem> {
    Ok(match value {
        w::EscalationDecision::Release => c::EscalationDecision::Release,
        w::EscalationDecision::Reject(row) => c::EscalationDecision::Reject {
            reason: text_at(&row.reason, limits.receiving().escalation_decision_reject_reason)?,
        },
        w::EscalationDecision::Pass => c::EscalationDecision::Pass,
    })
}
