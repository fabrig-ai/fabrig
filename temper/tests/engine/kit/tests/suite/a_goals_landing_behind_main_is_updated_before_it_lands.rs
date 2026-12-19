//! A goal's landing pull opens behind main when someone pushes to main while the landings wait: the forge takes
//! main into the goal's branch with no agent, and the goal lands its file beside the owner's.
//! A port of `goal_landing.rs`'s `a_closers_landing_checks_its_updates_head_and_lands_with_or_without_a_close_out`.
//!
//! The port drops the landing's `Updating` and `Checking` states, the update's count and the recorded CI reads
//! at the updated head, which the held branch's step tests hold (`the_landing_changes_own_update_of_the_goal_branch_is_not_drift`),
//! and the closer's close-out change. It keeps what a person sees: the landing's head moved on the goal's branch,
//! no run took part, and both files reach main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_goals_landing_behind_main_is_updated_before_it_lands() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("goal.md", "the goal"));
    let branch = format!("temper/{goal}/g{goal}");
    d.hold_landings(true);
    d.run_until_quiet();
    let before = d.tip(branch.as_bytes()).expect("the goal's branch holds its file");
    d.push(b"main", "owner.md", "beside");
    d.hold_landings(false);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"goal.md").as_deref(), Some(b"the goal".as_slice()), "the goal's file landed");
    assert_eq!(d.file(b"main", b"owner.md").as_deref(), Some(b"beside".as_slice()), "beside the owner's");
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert_ne!(pull.commit, before, "the landing's head moved: main was taken into the goal's branch");
    assert_eq!(d.runs(goal), 1, "no run updated the branch");
}
