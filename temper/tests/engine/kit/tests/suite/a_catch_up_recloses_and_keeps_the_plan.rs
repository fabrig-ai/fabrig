//! Main moves after a goal delivered its plan: the close finds the branch outdated, a catch-up follows, the close
//! is asked again and the goal lands its code, and its plan is still kept.
//!
//! A port of `goal_plan_close.rs`'s `a_catch_up_recloses_without_removing_the_plan`. The port plays the plan as
//! `a_closer_lands_code_and_keeps_the_delivered_plan` does, and drops the merge job's tree and the plan's file on
//! the goal's branch.
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_catch_up_recloses_and_keeps_the_plan() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Build the feature").file("feature.rs", "code"));
    d.save_document(goal, "plan.md", "How the feature goes.\n");
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.push(b"main", "main.md", "main work");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"main.md").as_deref(), Some(b"main work".as_slice()), "main's work stays");
    assert_eq!(d.file(b"main", b"feature.rs").as_deref(), Some(b"code".as_slice()), "the code landed");
    assert_eq!(d.file(b"main", b"plan.md"), None, "the plan did not");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("it asks for the goal's catch-up from main"), "{result}");
    assert_eq!(d.plan(goal), [("plan.md".to_owned(), "How the feature goes.\n".to_owned())], "the plan is kept");
}
