//! Main moves after a goal branched: the goal's first close finds its branch outdated, a change catches it up from
//! main, the close is asked again and the goal lands, with main's work and its own in main.
//!
//! A port of `goal_closes.rs`'s `an_outdated_close_catches_up_from_main_and_closes_again`. The port drops the close
//! changes' recorded tips, the closer's rows and the count of job attempts; a close outdated again after its catch-up
//! (`a_close_outdated_again_after_its_catch_up_holds_naming_both`) stays with the world's tests. The kit's close
//! command calls a branch outdated when it lacks a file main has.
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn an_outdated_close_catches_up_from_main_and_closes_again() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.push(b"main", "main.md", "main work");
    d.run_until_quiet();
    let view = d.task(goal);
    assert!(view.done, "the goal ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"main.md").as_deref(), Some(b"main work".as_slice()), "main's work stays");
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the goal's work landed");
    let result = String::from_utf8_lossy(&view.result.expect("the goal's result")).into_owned();
    assert!(result.contains("it asks for the goal's catch-up from main"), "{result}");
    assert_eq!(d.runs(goal), 1, "no escalation");
}
