//! A goal started in a home that lands into a branch other than main lands into it: its branch survives a restart,
//! the base moves meanwhile, and the goal's code reaches the base with the base's work kept; main is untouched.
//! A port of `roots_close.rs`'s `a_restored_stock_goal_catches_up_and_lands_into_its_recipe_base`.
//!
//! The port drops the close job's read of the base, the merge job's tree and the hold's recorded change text: it
//! reads the branches of the repository.
use temper_engine_kit::{Ask, GOAL, deploy_staged};

#[test]
fn a_stock_goal_restored_after_a_restart_lands_into_its_base() {
    let mut d = deploy_staged();
    let main = d.tip(b"main");
    d.hold_landings(true);
    let goal = d.work(&GOAL, Ask::words("Build the feature").file("feature.rs", "code"));
    d.run_until_quiet();
    d.restart();
    d.push(b"staging", "base.md", "base work");
    d.hold_landings(false);
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"staging", b"feature.rs").as_deref(), Some(b"code".as_slice()), "the code landed in its base");
    assert_eq!(d.file(b"staging", b"base.md").as_deref(), Some(b"base work".as_slice()), "the base's work stays");
    assert_eq!(d.tip(b"main"), main, "main did not move");
}
