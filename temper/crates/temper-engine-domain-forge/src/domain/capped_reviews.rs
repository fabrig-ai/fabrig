//! Consumption and push proof for named review rounds (temper/docs/design/domain/forge/change/review-rounds.md, 3–4).
use super::{Domain, Env, Limits, PendingStep, change, writes};
use crate::ChangeRow;
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::List;

/// A capped verdict may count even when the head or revision it judged no longer applies.
pub(super) fn applicable(row: &ChangeRow, number: u64, head: Commit) -> bool {
    if row.frozen() || row.change.last_head != Some(head) || row.spec_revision != row.gate_revision {
        return false;
    }
    let state = if let change::State::Held { was, .. } = &row.change.state { was.as_ref() } else { &row.change.state };
    if let change::State::Gating { head: checked, .. } = state
        && *checked == head
    {
        for review in &row.change.capped_reviews {
            if review.number == number {
                return review.spent < review.max_verdicts;
            }
        }
    }
    false
}

/// The caller will retire the expected child's terminal in the same hot row.
pub(super) fn spend(row: &mut ChangeRow, number: u64, head: Commit, status: change::Status, applies: bool) {
    for review in &mut row.change.capped_reviews {
        if review.number != number || review.spent >= review.max_verdicts {
            continue;
        }
        review.spent = review.spent.saturating_add(1);
        if applies {
            if status == change::Status::Passed {
                review.evidence = change::ReviewEvidence::Finished { revision: row.gate_revision };
            } else if status == change::Status::Failed && review.spent == review.max_verdicts {
                review.evidence = change::ReviewEvidence::Repair { revision: row.gate_revision, head };
            }
        }
        break;
    }
    if !applies && let change::State::Gating { asked, .. } = &mut row.change.state {
        // Unlike a failure, a superseded verdict should not seed a retry or a repair.
        let mut remaining = List::with_capacity(u32::try_from(asked.len()).expect("bounded gates"));
        for prior in asked.as_ref() {
            if *prior != number {
                remaining.push(*prior).expect("bounded gates");
            }
        }
        *asked = remaining.into_boxed();
    }
}

/// Outside-head adoption invalidates proof, not the spending account.
pub(super) fn invalidate(row: &mut ChangeRow) {
    invalidate_evidence(row);
    row.verdicts = without_capped_reports(row, &row.verdicts);
}

pub(super) fn invalidate_evidence(row: &mut ChangeRow) {
    for review in &mut row.change.capped_reviews {
        review.evidence = change::ReviewEvidence::None;
    }
}

pub(super) fn without_capped_reports(row: &ChangeRow, prior: &[change::GateReport]) -> Box<[change::GateReport]> {
    let mut reports = List::with_capacity(u32::try_from(prior.len()).expect("bounded gate reports"));
    for report in prior {
        if !row.change.review_capped(report.number) {
            reports.push(*report).expect("bounded gate reports");
        }
    }
    reports.into_boxed()
}

/// The final repair borrows the durable delegate slot for its identity, start and terminal.
pub(super) fn repair(row: &ChangeRow) -> Option<(u64, u64)> {
    let Some((child, change::Delegate::Repair(change::Repair::Gate(number)))) = row.delegate else {
        return None;
    };
    for review in &row.change.capped_reviews {
        if review.number == number && review.spent == review.max_verdicts {
            return Some((child, number));
        }
    }
    None
}

pub(super) fn awaits_final_repair(row: &ChangeRow) -> bool {
    if let Some((_, number)) = repair(row) { row.final_review_head(number).is_some() } else { false }
}

pub(super) fn ended_repair(row: &ChangeRow) -> Option<u64> {
    if row.delegate_status == change::Status::Passed || row.delegate_status == change::Status::Failed {
        Some(repair(row)?.0)
    } else {
        None
    }
}

pub(super) fn verified_direct_repair(
    d: &Domain,
    env: &Env<Limits>,
    row: &ChangeRow,
    pending: &PendingStep,
) -> Option<u64> {
    if row.source.is_some()
        || !pending.branch_fresh
        || pending.behind.is_some()
        || pending.drift.is_some()
        || pending.adopts_drift
    {
        return None;
    }
    verified_push(d, env, row, pending.final_repair, pending.branch?)
}

/// The write record has already judged this fresh read at the writing branch, not a pulled tip or an ancestry range.
pub(super) fn verified_push(
    d: &Domain,
    env: &Env<Limits>,
    row: &ChangeRow,
    observed_after: Option<u64>,
    tip: Commit,
) -> Option<u64> {
    let (child, number) = repair(row)?;
    if row.delegate_status != change::Status::Passed || observed_after != Some(child) || row.delegate_flake {
        return None;
    }
    row.final_review_head(number)?;
    if tip == row.delegate_head? {
        return None;
    }
    let name = writes::branch(&env.limits, row.repository, row.writing_branch())?;
    if writes::confirmed_child_push(d, &name, child, tip) { Some(number) } else { None }
}

pub(super) fn keep_repair_step(
    row: &mut ChangeRow,
    prior: &change::Change,
    pending: &PendingStep,
    decision: &change::Decision,
) {
    if let change::Decision::Delegate(change::Delegate::Repair(change::Repair::Gate(number))) = decision
        && row.final_review_head(*number).is_some()
    {
        row.delegate_head = pending.source_tip.or(pending.branch);
    }
    if let change::State::Repairing { requested: true, why: change::Repair::Gate(number) } = prior.state
        && prior.review_capped(number)
        && let Some((_, change::Delegate::Repair(change::Repair::Gate(task_gate)))) = row.delegate
        && task_gate == number
        && row.change.state != prior.state
        && let change::Decision::None = decision
    {
        row.delegate = None;
        row.delegate_status = change::Status::Unknown;
    }
}
