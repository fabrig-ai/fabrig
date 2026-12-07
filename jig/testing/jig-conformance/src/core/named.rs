//! Revisions explicitly named at peer boundaries and in durable procedure steps.
use super::{core, people, r, tasks};
use jig_domain_contract::ops;
use std::collections::{BTreeMap, BTreeSet};

fn named(task: u64, revision: r::Revision) -> r::Observed {
    r::Observed::Named { task, revision }
}

pub(super) fn party(ops: &[ops::Op], compound: bool) -> Vec<r::Observed> {
    if !compound {
        if let [ops::Op::DecideEscalation { task, revision, .. }] = ops {
            return vec![named(*task, r::Revision::Hold(*revision))];
        }
        if let [ops::Op::Propose { proposed: ops::Proposed::Amend { task, revision, amendment }, .. }] = ops {
            return spec(*task, *revision, party_priority(amendment));
        }
    }
    ops.iter().flat_map(operation).collect()
}

fn operation(operation: &ops::Op) -> Vec<r::Observed> {
    if let ops::Op::Amend { task, revision, change: ops::Amending::People { amendment, release } } = operation {
        let mut observed = spec(*task, *revision, party_priority(amendment));
        observed.extend(release.map(|r| named(*task, r::Revision::Hold(r))));
        return observed;
    }
    if let ops::Op::Release { task, revision, .. } = operation {
        return vec![named(*task, r::Revision::Hold(*revision))];
    }
    Vec::new()
}

pub(super) fn run(action: &ops::Op) -> Vec<r::Observed> {
    if let ops::Op::Amend { task: target, revision, change: ops::Amending::Tasks { amendment, .. } } = action {
        let mut observed = spec(*target, *revision, run_priority(amendment));
        observed.extend(amendment.release.map(|r| named(*target, r::Revision::Hold(r))));
        return observed;
    }
    if let ops::Op::Release { task: target, revision, .. } | ops::Op::DecideEscalation { task: target, revision, .. } =
        action
    {
        return vec![named(*target, r::Revision::Hold(*revision))];
    }
    Vec::new()
}

pub(in crate::core) fn procedure(ops: &[ops::Op]) -> Vec<r::Observed> {
    ops.iter()
        .flat_map(|op| {
            if let ops::Op::Amend {
                task,
                revision,
                change: ops::Amending::Tasks { amendment, keep_parameters: false },
            } = op
            {
                spec(*task, *revision, run_priority(amendment))
            } else {
                Vec::new()
            }
        })
        .collect()
}

// Priority alone names no specification; it cannot fund a later amendment.
fn spec(task: u64, revision: u64, priority: bool) -> Vec<r::Observed> {
    if priority { Vec::new() } else { vec![named(task, r::Revision::Spec(revision))] }
}

fn party_priority(amendment: &people::Amendment) -> bool {
    matches!(amendment.tracked, Some(people::Tracking::Tracked { .. }))
        && amendment.addressed.is_none()
        && amendment.instructions.is_none()
        && amendment.spec.is_none()
        && amendment.wake.is_none()
        && amendment.dependencies.is_none()
        && amendment.authority.is_none()
}

fn run_priority(amendment: &tasks::Amendment) -> bool {
    matches!(amendment.tracked, Some(tasks::Tracking::Tracked { .. }))
        && amendment.addressed.is_none()
        && amendment.instructions.is_none()
        && amendment.spec.is_none()
        && amendment.wake.is_none()
        && amendment.dependencies.is_none()
        && amendment.authority.is_none()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Names {
    pending: BTreeMap<u64, Vec<super::super::NamedRevision>>,
    seen: BTreeSet<(u16, u64, u16)>,
    standing: BTreeMap<u64, Vec<(u64, u64)>>,
}
impl Names {
    pub(super) fn submitted(
        &mut self,
        commit: Option<&super::super::Commit<'_>>,
        named: Vec<super::super::NamedRevision>,
    ) {
        if let Some(commit) = commit {
            self.pending.insert(commit.number, named);
            let standing = revised_by_deployment(commit);
            if !standing.is_empty() {
                self.standing.insert(commit.number, standing);
            }
        }
    }
    pub(super) fn durable(&mut self, applied: u64) -> Vec<r::Observed> {
        let mut observed = Vec::new();
        while let Some((&number, _)) = self.pending.first_key_value() {
            if number > applied {
                break;
            }
            if let Some(standing) = self.standing.remove(&number) {
                observed.extend(standing.into_iter().map(|(task, revision)| named(task, r::Revision::Spec(revision))));
            }
            for revision in self.pending.remove(&number).expect("pending commit") {
                if self.seen.insert((revision.connector, revision.owner, revision.step)) {
                    observed.extend(spec(revision.task, revision.revision, revision.priority));
                }
            }
        }
        observed
    }
}

// A placed-hold revision names releases of the tasks that record currently holds.
// Derive these names from the peer's explicit ask and the previous durable rows.
pub(super) fn placed_party(store: &super::super::Store<'_>, op: &ops::Op) -> Vec<r::Observed> {
    if let ops::Op::Lift { hold, revision, with_tasks: true } = op {
        return placed_names(store, *hold, *revision, None);
    }
    if let ops::Op::DecideProposal {
        proposer: people::Proposer::Task(proposer),
        proposal,
        decision: people::ProposalDecision::Accept,
        ..
    } = op
    {
        return proposal_names(store, *proposer, *proposal);
    }
    Vec::new()
}
pub(super) fn placed_run(store: &super::super::Store<'_>, action: &ops::Op) -> Vec<r::Observed> {
    if let ops::Op::DecideProposal {
        proposer: ops::party::Proposer::Task(proposer),
        proposal,
        decision: ops::party::ProposalDecision::Accept,
        running: None,
    } = action
    {
        proposal_names(store, *proposer, *proposal)
    } else {
        Vec::new()
    }
}
fn proposal_names(store: &super::super::Store<'_>, proposer: u64, proposal: u64) -> Vec<r::Observed> {
    let key = core::Key::Tasks(tasks::Key::Live(proposer));
    if let Some(core::Record::Tasks(tasks::Stored::Live(row))) = store.rows.get(&key)
        && let Some(p) = &row.proposal
        && p.number == proposal
        && let tasks::ProposalAction::ReleasePlaced { task, hold, revision } = p.action
    {
        return placed_names(store, hold, revision, Some(task));
    }
    Vec::new()
}
fn placed_names(store: &super::super::Store<'_>, number: u64, revision: u64, only: Option<u64>) -> Vec<r::Observed> {
    let key = core::Key::Tasks(tasks::Key::PlacedHold(number));
    let Some(core::Record::Tasks(tasks::Stored::PlacedHold(hold))) = store.rows.get(&key) else {
        return Vec::new();
    };
    if hold.revision != revision || hold.lifted {
        return Vec::new();
    }
    let whole = only.is_none() || matches!(hold.scope, tasks::Scope::Subtree { task } if Some(task) == only);
    store
        .rows
        .values()
        .filter_map(|row| {
            if let core::Record::Tasks(tasks::Stored::Live(row)) = row
                && row.placed == Some(number)
                && (whole || only == Some(row.number))
                && (only == Some(row.number)
                    || matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Placed { .. }, .. }))
            {
                Some(named(row.number, r::Revision::Hold(row.revisions.hold)))
            } else {
                None
            }
        })
        .collect()
}

// A revisionless standing amendment chooses its revision at the commit, not
// when the connector sends it. Pair its successful answer with the new row in
// the same decision: a refused or replayed act gives no revision evidence.
fn revised_by_deployment(commit: &super::super::Commit<'_>) -> Vec<(u64, u64)> {
    use super::super::Write;
    let mut revised = Vec::new();
    for write in &commit.writes {
        if let Write::Save(core::Record::People(people::Stored::Acted {
            act,
            outcome: people::Outcome::Amended { task, .. },
            ..
        })) = write
            && matches!(&act.op, ops::Op::AmendStanding { task: edited, .. } if edited == task)
            && let Some(revision) = commit.writes.iter().rev().find_map(|write| match write {
                Write::Save(core::Record::Tasks(tasks::Stored::Live(row))) if row.number == *task => {
                    row.revisions.spec.checked_sub(1)
                }
                _ => None,
            })
        {
            revised.push((*task, revision));
        }
    }
    revised
}
