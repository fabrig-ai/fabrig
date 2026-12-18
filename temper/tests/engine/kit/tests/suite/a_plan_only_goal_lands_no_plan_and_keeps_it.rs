//! A goal that delivers a plan and no code lands none of it: only its close's own status reaches main, and the
//! plan is kept on the goal's record.
//!
//! A port of `goal_plan_close.rs`'s `a_closer_keeps_a_plan_only_goal_without_landing`. The port plays the plan as
//! `a_closer_lands_code_and_keeps_the_delivered_plan` does. A goal whose plan is its documents has nothing of the
//! plan on its branch, so the closer's landing is its close's status alone: the "lands nothing" of a `.goal/` plan
//! stays with the world's tests. It drops the closer's rows and the exact words of the landing line.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_plan_only_goal_lands_no_plan_and_keeps_it() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Plan the feature"));
    d.goal_plans(goal, "plan.md", "How the feature goes.\n");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {view:?}");
    assert_eq!(d.file(b"main", b"plan.md"), None, "the plan did not land");
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("the close's own pull: {pulls:?}") };
    assert_eq!(pull.size.files, 1, "the close's status alone: {pull:?}");
    assert_eq!(d.plan(goal), [("plan.md".to_owned(), "How the feature goes.\n".to_owned())], "the plan is kept");
}
