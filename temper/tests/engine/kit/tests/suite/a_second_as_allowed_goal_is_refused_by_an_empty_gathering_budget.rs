//! A goal started under a milestone with the budget its person allows takes the milestone's whole budget; a
//! second such goal finds none left and is refused, and the milestone keeps its one goal.
//!
//! A port of the client world's `milestone_tools::a_second_as_allowed_goal_cannot_use_an_empty_gathering_budget`.
//! The port keeps the refusal and what stays of the milestone; the ctl's print of the refusal is a step test of
//! `temper-client-tools` (`jig::acts`).
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Budgets, MILESTONE, deploy};

#[test]
fn a_second_as_allowed_goal_is_refused_by_an_empty_gathering_budget() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let milestone = d.try_work_as_allowed(&MILESTONE, "Store shape", None).expect("the milestone is started");
    let goal = d.try_work_as_allowed(&MILESTONE, "T1 · first\n\nThe first.", Some(milestone)).expect("the first goal");
    let refused = d.try_work_as_allowed(&MILESTONE, "T2 · second\n\nThe second.", Some(milestone));
    let why = refused.expect_err("the second goal has no budget left to be allowed");
    assert!(why.contains("Budget { needs: 1, left: 0 }"), "it is refused for its budget: {why}");
    assert!(!matches!(d.task(milestone).phase, PhaseLine::Ended), "the milestone is still gathering");
    assert_eq!(d.delegates_of(milestone), [goal], "it keeps its one goal");
    d.close();
}
