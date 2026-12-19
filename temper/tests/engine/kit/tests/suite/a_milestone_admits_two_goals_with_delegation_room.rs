//! A milestone admits a goal and then a goal that waits for it, each with room to delegate, the second with one
//! task less than the first.
//!
//! A port of the client world's `milestone_tools::a_milestone_admits_two_goals_with_delegation_room`. The port
//! keeps the admission, the wait and the room; the ctl's prints of the start and of `milestone show` are step
//! tests of `temper-client-tools` (`jig::milestone`, `way`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, Budgets, GOAL, MILESTONE, deploy};

#[test]
fn a_milestone_admits_two_goals_with_delegation_room() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let milestone = d.try_work_as_allowed(&MILESTONE, "Second", None).expect("the milestone is started");
    let first = d.work(&GOAL, Ask::words("T1 · first\n\nThe first.").budget(10).into(milestone));
    let second = d.work(&GOAL, Ask::words("T2 · second\n\nThe second.").budget(10).into(milestone).after(&[first]));
    assert!(d.delegation_room(first) > 0, "the first goal may delegate");
    assert_eq!(d.delegation_room(second) + 1, d.delegation_room(first), "the second has one task less");
    let PhaseLine::Waiting { dependencies, .. } = d.task(second).phase else { panic!("the second goal waits") };
    assert_eq!(dependencies.as_slice(), [first], "the second waits for the first");
    d.close();
}
