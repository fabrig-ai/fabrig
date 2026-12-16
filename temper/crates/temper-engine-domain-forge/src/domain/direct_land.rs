//! Queue land jobs and their write readback (temper/docs/design/domain/forge/change/direct.md, 3).
use super::{Domain, PendingStep, change, writes};
use crate::{ChangeRow, Limits, Name};
use alloc::boxed::Box;
use skein_forge::api::{Answer, Commit, Error};
use skein_lib::bytes;
use temper_engine_domain_forge_vocabulary::writes::{Operation, Sender, WriteState};

pub(super) fn upstream(d: &Domain, row: &ChangeRow, limits: &Limits) -> Option<Box<[u8]>> {
    let name = writes::branch(limits, row.repository, &row.base)?;
    if super::goal_branch::is_goal(d, &name) && d.goal_branch_holder(&name).is_some() {
        d.close_base(row.repository, &row.base, limits)
    } else {
        None
    }
}

/// The leased push identifies a landing even when the answer was lost or a subsequent push moved on.
pub(super) fn receipt(d: &Domain, row: &ChangeRow, limits: &Limits) -> Option<change::DirectLand> {
    let Some((child, change::Delegate::Land { tip, .. })) = row.delegate else { return row.land };
    let name = writes::branch(limits, row.repository, &row.base)?;
    let mut owed = false;
    if let Some(record) = d.writes.get(&name) {
        for entry in record.entries.iter().rev() {
            if let Sender::Attempt { task, .. } = entry.sender
                && task == child
                && let Operation::Push { before: Some(before), after: commit } = entry.operation
                && before == tip
            {
                if entry.state == WriteState::Confirmed {
                    if let Some(land @ change::DirectLand::Landed { commit: kept, .. }) = row.land
                        && kept == commit
                    {
                        return Some(land);
                    }
                    return Some(change::DirectLand::Landed { commit, tip, merged: None });
                }
                owed |= entry.state.unsettled();
            }
        }
    }
    if owed && !is_landed(row.land) { None } else { row.land }
}

fn is_landed(land: Option<change::DirectLand>) -> bool {
    match land {
        Some(change::DirectLand::Landed { .. }) => true,
        Some(
            change::DirectLand::Conflict
            | change::DirectLand::Stale
            | change::DirectLand::Lost
            | change::DirectLand::Failed,
        )
        | None => false,
    }
}

pub(super) fn was_merge(result: Result<Answer, Error>, commit: Commit, tip: Commit, head: Commit) -> Option<bool> {
    let Ok(Answer::Commits { commits, .. }) = result else { return None };
    let entry = commits.first()?;
    if entry.id != commit {
        return None;
    }
    match entry.parents.as_ref() {
        [base] if *base == tip => Some(false),
        [base, member] if *base == tip && *member == head => Some(true),
        _ => None,
    }
}

pub(super) fn ended(row: &mut ChangeRow, tip: Commit, status: change::Status, lost: bool, words: &[u8]) {
    use crate::jobs::LandAnswer;
    use change::DirectLand;
    row.land = Some(if status == change::Status::Passed {
        match crate::jobs::landed(words) {
            LandAnswer::Landed { commit } => DirectLand::Landed { commit, tip, merged: None },
            LandAnswer::Conflict { .. } => DirectLand::Conflict,
            LandAnswer::Stale { .. } => DirectLand::Stale,
            LandAnswer::Invalid => failed(row, b"invalid answer"),
        }
    } else if lost {
        DirectLand::Lost
    } else {
        failed(row, words)
    });
}

fn failed(row: &mut ChangeRow, why: &[u8]) -> change::DirectLand {
    row.delegate_status = change::Status::Failed;
    row.producer_failure = Some(crate::text::fit(
        &bytes::concat(&[b"its land job failed: ", why]),
        skein_lib::usize_of(crate::EFFECT_ACCOUNT_BYTES),
        b"...",
    ));
    change::DirectLand::Failed
}

pub(super) fn facts(d: &Domain, row: &ChangeRow, pending: &PendingStep, limits: &Limits) -> Option<change::DirectLand> {
    if pending.land.is_some() { pending.land } else { receipt(d, row, limits) }
}

impl Domain {
    /// A goal keeps news of its own admitted push even if the job is still answering.
    pub(crate) fn direct_landing_news(&self, task: u64, name: &Name, commit: Commit) -> bool {
        let Some(row) = self.changes.get(&task) else { return false };
        let Some((child, change::Delegate::Land { .. })) = row.delegate else { return false };
        row.repository.forge == name.forge
            && row.repository.repository == name.repository
            && crate::items::branch_matches(name, &row.base)
            && writes::confirmed_child_push(self, name, child, commit)
    }
}

pub(super) fn waiting_on_push(d: &Domain, name: &Name, child: u64) -> Option<u64> {
    for (task, row) in &d.changes {
        if let Some((job, change::Delegate::Land { .. })) = row.delegate
            && job == child
            && row.repository.forge == name.forge
            && row.repository.repository == name.repository
            && crate::items::branch_matches(name, &row.base)
            && let change::State::Landing { .. } = row.change.state
        {
            return Some(*task);
        }
    }
    None
}

/// Settlement can change a landing's answer without changing the branch's recorded tip.
pub(super) fn write_settled(d: &mut Domain, name: &Name, child: u64) {
    if let Some(task) = waiting_on_push(d, name, child) {
        d.procedure_wakes.insert(task, true).expect("one wake per direct landing");
    }
}

/// An unsent job leaves the decision at First, unless the merge judge refused it.
pub(super) fn veto(
    d: &mut Domain,
    env: &skein_lib::Env<Limits>,
    task: u64,
    refusal: Option<Box<[u8]>>,
    out: &mut skein_lib::Queue<crate::Request>,
) {
    let Some(mut row) = d.changes.get(&task).cloned() else { return };
    let change::State::Landing { head } = row.change.state else { return };
    let before = crate::panel::ready(&row);
    row.change.state = change::State::First { head, ready_since: row.change.ready_since.unwrap_or(row.change.since) };
    if let Some(words) = refusal {
        let mut hold = change::Hold::new(change::Cause::Failed, env.wall);
        hold.words = words;
        super::save_stalled_change(d, env, row, hold, out);
    } else {
        let owned = row.change.owns_turn;
        let _yielded = super::yield_approval_turn(d, &mut row);
        super::wake_after_turn(d, &row, owned);
        super::save_queue_change(d, env, before, row, out);
    }
}
