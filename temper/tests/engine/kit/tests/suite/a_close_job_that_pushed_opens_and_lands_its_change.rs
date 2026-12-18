//! A goal's close job that pushed a commit opens its close change's pull and lands it: the change ends done with a
//! change, and the close's commit is in main with the goal's work.
//!
//! A port of `close_change.rs`'s `a_close_job_that_pushed_opens_and_lands_its_change`. The port drops the hand-made
//! change and its request (the closer makes both), the pull's fields, the job's rows and the merge count; the fresh
//! job after a failed one stays with the world's tests, as do the retries and the held workspaces.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_close_job_that_pushed_opens_and_lands_its_change() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until_quiet();
    let closer = *d.children(goal).last().expect("the goal's closer");
    let close = d.children(closer)[0];
    let view = d.task(close);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the close change ended done: {view:?}");
    let result = String::from_utf8_lossy(&view.result.expect("the close change's result")).into_owned();
    assert!(!result.contains("Nothing to settle"), "it ended with a change: {result}");
    assert!(d.file(b"main", b"status").is_some(), "the close's commit landed with the goal's work");
    assert!(d.task(goal).done, "the goal ended done");
}
