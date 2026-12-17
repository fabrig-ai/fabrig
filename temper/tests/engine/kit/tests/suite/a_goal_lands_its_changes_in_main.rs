//! A goal with two files lands both in main, as `stock_goal`'s queue story does.
//!
//! The port drops what the kit does not look at: the land request's fields, the commit trailers on the
//! goal branch, the recorded forge reads (no pulls or CI for a member), and "main waits for CI".
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_goal_lands_its_changes_in_main() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended), "the goal ended: {:?}", view.phase);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"two".as_slice()));
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert_eq!(pull.base.as_ref(), b"main");
    assert_eq!(pull.head.as_ref(), format!("temper/{goal}/g{goal}").as_bytes(), "the goal's branch");
    assert!(pull.merged.is_some(), "the pull merged");
}
