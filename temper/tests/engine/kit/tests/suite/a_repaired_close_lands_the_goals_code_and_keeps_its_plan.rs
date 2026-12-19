//! A goal delivers a plan beside its code and its close is refused: the goal repairs and releases the close, which
//! asks again on the repaired branch, and the goal ends with code and repair in main, its plan kept and not landed.
//!
//! A port of `goal_plan_close.rs`'s `a_repair_reopens_a_refused_close_without_removing_the_plan`. The port plays
//! the plan as `a_closer_lands_code_and_keeps_the_delivered_plan` does. It drops the closer's superseded close and
//! the repair's base, the rows of the units of the closer, and the plan's file on the goal's branch.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_repaired_close_lands_the_goals_code_and_keeps_its_plan() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Build the feature").file("feature.rs", "code"));
    d.goal_plans(goal, "plan.md", "How the feature goes.\n");
    d.close_refuses(goal, &["test A::rules rule_00"]);
    d.goal_repairs_and_releases(goal, "repair.md", "fixed");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {view:?}");
    assert_eq!(d.file(b"main", b"feature.rs").as_deref(), Some(b"code".as_slice()), "the code landed");
    assert_eq!(d.file(b"main", b"repair.md").as_deref(), Some(b"fixed".as_slice()), "the repair landed");
    assert_eq!(d.file(b"main", b"plan.md"), None, "the plan did not");
    assert_eq!(d.plan(goal), [("plan.md".to_owned(), "How the feature goes.\n".to_owned())], "the plan is kept");
}
