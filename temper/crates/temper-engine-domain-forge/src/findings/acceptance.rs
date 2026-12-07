//! Judge a goal's routed findings from kept claims and branch holds (temper/docs/design/domain/finding-acceptance.md, 5).
use super::{Finding, FindingKind, FindingState};
use crate::{CloserRow, Domain, Request};
use alloc::boxed::Box;
use skein_lib::{List, Queue};
use temper_engine_domain_forge_closer::AcceptanceStands;

#[derive(Debug)]
pub struct GoalAcceptance {
    pub set: Box<[u32]>,
    pub left: Box<[u32]>,
}

impl Domain {
    /// A supplied set stays fenced; otherwise take the findings routed here now.
    #[must_use]
    pub fn goal_acceptance(&self, project: u32, goal: u64, set: Option<&[u32]>) -> GoalAcceptance {
        let mut left = List::uncapped();
        let set = if let Some(set) = set {
            for &number in set {
                if let Some(row) = self.finding(project, number)
                    && routed_to(row, goal)
                    && !passes(self, row, goal)
                {
                    left.push(number).expect("bounded finding set");
                }
            }
            Box::from(set)
        } else {
            let mut routed = List::uncapped();
            for (_, row) in self.findings(project) {
                if routed_to(row, goal) {
                    routed.push(row.number).expect("bounded project findings");
                    if !passes(self, row, goal) {
                        left.push(row.number).expect("bounded project findings");
                    }
                }
            }
            routed.into_boxed()
        };
        GoalAcceptance { set, left: left.into_boxed() }
    }
}

pub(crate) fn routed_to(row: &Finding, goal: u64) -> bool {
    routed_goal(Some(row)) == Some(goal)
}

fn routed_goal(row: Option<&Finding>) -> Option<u64> {
    let row = row?;
    if row.state == FindingState::Routed { row.goal } else { None }
}

/// The recheck runs in the root after the write, including the rest of a landing's claims.
pub(crate) fn finding_write(d: &Domain, project: u32, number: u32, after: Option<&Finding>, out: &mut Queue<Request>) {
    let before = routed_goal(d.finding(project, number));
    let after = routed_goal(after);
    for (_, closer) in &d.closing.rows {
        if let Some(revision) = held_revision(d, closer, project)
            && (before == Some(closer.goal)
                || after == Some(closer.goal)
                || closer.closer.acceptance.set.contains(&number))
        {
            out.push(Request::RecheckAcceptance { task: closer.task, project, revision });
        }
    }
}

pub(crate) fn landing(d: &Domain, project: u32, goal: u64, out: &mut Queue<Request>) {
    for (_, closer) in &d.closing.rows {
        if closer.goal == goal
            && let Some(revision) = held_revision(d, closer, project)
        {
            out.push(Request::RecheckAcceptance { task: closer.task, project, revision });
        }
    }
}

fn held_revision(d: &Domain, closer: &CloserRow, project: u32) -> Option<u64> {
    if closer.done || closer.closer.acceptance.stands != AcceptanceStands::Held {
        return None;
    }
    let (held_project, revision, held) = d.task_hold(closer.task)?;
    if *held_project == project
        && held.why == jig_domain_core_vocabulary::tasks::Hold::Procedure
        && held.entry.is_none()
    {
        Some(*revision)
    } else {
        None
    }
}

fn passes(domain: &Domain, row: &Finding, goal: u64) -> bool {
    if row.kind == FindingKind::Red && row.cleared.is_some() {
        return true;
    }
    let Some(claim) = &row.claim else { return false };
    domain.goal_branch_holder(&crate::branch_name(claim.repository, &claim.branch)) == Some(goal)
}
