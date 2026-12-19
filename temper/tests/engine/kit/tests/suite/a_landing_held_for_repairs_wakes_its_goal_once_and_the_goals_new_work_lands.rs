//! A goal's landing that CI keeps red past its one repair holds, and the goal is woken once. The goal starts a change
//! for the fix and releases the landing: the fix lands in the goal's branch, the closer closes again on it, and the
//! goal ends with both files in main.
//!
//! A port of `goal_closes.rs`'s `a_held_landing_wakes_the_goal_once` and
//! `a_goal_woken_by_an_escalation_that_makes_a_change_closes_after_it`. The port drops the landing's recorded heads,
//! the closer's close list and the close request's words, and the goal's report of the fix's title: it reads the
//! goal's wakes, the closer's changes and main.
use temper_engine_kit::{Ask, GOAL, deploy_repairing};

#[test]
fn a_landing_held_for_repairs_wakes_its_goal_once_and_the_goals_new_work_lands() {
    let mut d = deploy_repairing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    // The landing's first head and its one repair are red; the fix the goal then makes passes.
    d.ci_fails(goal, 3);
    d.goal_repairs_and_releases(goal, "repair.md", "fixed");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.runs(goal), 2, "the held landing woke the goal once");
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the goal's file landed");
    assert_eq!(d.file(b"main", b"repair.md").as_deref(), Some(b"fixed".as_slice()), "the goal's new work landed");
    let closer = d.children(goal)[1];
    assert_eq!(d.children(closer).len(), 4, "a close and a landing, then a second close and landing for the new work");
}
