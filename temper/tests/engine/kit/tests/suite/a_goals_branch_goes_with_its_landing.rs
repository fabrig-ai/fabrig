//! A goal holds its own branch while it works, and the branch is gone once the goal's changes have landed in main.
//! A goal cancelled before it lands leaves its branch where it was.
//! A port of `goal_landing.rs`'s `a_goal_closing_after_its_landing_deletes_its_branch` and
//! `a_goal_closing_after_cancelling_its_landing_keeps_its_branch`.
//!
//! The port drops what the kit does not look at: the closer's heard result, the goal's forge hold and writer
//! slot, the delete write, the plan's merge counts and the landing task cancelled alone: the kit holds the
//! landings, so a cancelled goal is the case it tells. The landings are held so the branch can be read between
//! the goal's changes and its landing; the branch is read from the forge as a person sees it.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_goals_branch_goes_with_its_landing() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    let branch = format!("temper/{goal}/g{goal}");
    d.hold_landings(true);
    d.run_until_quiet();
    assert!(d.tip(branch.as_bytes()).is_some(), "the goal's branch exists while landings wait");
    assert_eq!(d.file(b"main", b"first.md"), None, "main has not got the file");
    d.hold_landings(false);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "the landing put it in main");
    assert_eq!(d.tip(branch.as_bytes()), None, "the goal's branch is gone");
}

#[test]
fn a_goal_cancelled_with_its_landing_keeps_its_branch() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    let branch = format!("temper/{goal}/g{goal}");
    d.hold_landings(true);
    d.run_until_quiet();
    let tip = d.tip(branch.as_bytes()).expect("the goal's branch");
    d.cancel_task(goal, "Not wanted");
    d.run_until_quiet();
    assert!(matches!(d.task(goal).phase, PhaseLine::Ended) && !d.task(goal).done, "the goal ended cancelled");
    assert_eq!(d.file(b"main", b"first.md"), None);
    assert_eq!(d.tip(branch.as_bytes()), Some(tip), "the branch stays at its tip");
}
