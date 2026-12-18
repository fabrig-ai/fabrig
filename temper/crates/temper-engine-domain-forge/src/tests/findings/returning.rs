//! A routed goal's return of a finding (domain/finding-acceptance.md, 4).
use super::*;
use crate::findings::{FindingRepair, RepairJudging};

const GOAL: u64 = 91;
const WHY: &[u8] = b"not this goal's";

fn routed_domain() -> Domain {
    let mut d = domain();
    for (number, state, goal) in [(1, FindingState::Routed, Some(GOAL)), (2, FindingState::New, None)] {
        let mut row = blamed_red(number, state);
        row.kind = FindingKind::Qa;
        row.goal = goal;
        d.keep_finding_row(&LIMITS, row);
    }
    d
}

fn give_back(d: &Domain, task: u64, number: u32) -> Result<FindingWrite, FindingRefusal> {
    d.prepare_return_finding(task, ReturnFinding { project: 1, number, why: WHY.into() })
}

#[test]
fn a_return_refuses_a_missing_unrouted_or_another_tasks_finding() {
    let d = routed_domain();
    assert_eq!(give_back(&d, GOAL, 90).err(), Some(FindingRefusal::NoFinding));
    assert_eq!(
        give_back(&d, GOAL, 2).err(),
        Some(FindingRefusal::Words(b"finding 1/2 is not routed to you: it is new".as_slice().into()))
    );
    assert_eq!(
        give_back(&d, 92, 1).err(),
        Some(FindingRefusal::Words(b"finding 1/1 is routed to task 91, not to you".as_slice().into()))
    );
    assert_eq!(d.finding(1, 1).unwrap().state, FindingState::Routed, "a refusal changes nothing");
}

#[test]
fn a_return_makes_the_finding_new_and_its_hander_the_goal_keeping_the_rest() {
    let d = routed_domain();
    let before = d.finding(1, 1).unwrap().clone();
    let returned = give_back(&d, GOAL, 1).unwrap().row;
    assert_eq!((returned.state, returned.goal), (FindingState::New, None));
    assert_eq!((returned.hander, returned.why.as_deref()), (Some(Filer::Task(GOAL)), Some(WHY)));
    assert_eq!(
        (&returned.area, &returned.claim, &returned.blame, &returned.signature),
        (&before.area, &before.claim, &before.blame, &before.signature)
    );
}

#[test]
fn returning_a_repairs_finding_releases_its_cap_and_keeps_its_failures() {
    let mut d = routed_domain();
    let mut row = d.finding(1, 1).unwrap().clone();
    let repair = |goal, until, judging| FindingRepair {
        goal,
        made: true,
        attempts: 1,
        cancelled: false,
        failing: Box::new([b"suite.alpha".as_slice().into()]),
        until,
        judging,
        answered: false,
    };
    row.repair = Some(repair(GOAL, Some(Wall::from_nanos(999)), Some(RepairJudging::After(3))));
    d.keep_finding_row(&LIMITS, row);
    let returned = give_back(&d, GOAL, 1).unwrap().row;
    assert_eq!(returned.repair, Some(repair(GOAL, None, None)));
    assert_eq!(returned.blame, d.finding(1, 1).unwrap().blame);
}
