//! Judge a goal's routed findings from kept claims and branch holds (temper/docs/design/domain/finding-acceptance.md, 5).
use super::{Finding, FindingKind, FindingState};
use crate::Domain;
use alloc::boxed::Box;
use skein_lib::List;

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
    row.state == FindingState::Routed && row.goal == Some(goal)
}

fn passes(domain: &Domain, row: &Finding, goal: u64) -> bool {
    if row.kind == FindingKind::Red && row.cleared.is_some() {
        return true;
    }
    let Some(claim) = &row.claim else { return false };
    domain.goal_branch_holder(&crate::branch_name(claim.repository, &claim.branch)) == Some(goal)
}
