//! A goal's close job that settled nothing and pushed no commit ends its close change with no change, and nothing
//! of the close reaches main.
//!
//! A port of `close_change.rs`'s `a_close_job_that_pushed_nothing_ends_the_change_with_no_change`. The port drops
//! the hand-made change and its request, the pull's absence, the job's rows and the merge count; the fresh job after
//! a failed one stays with the world's tests.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, GOAL, deploy_closing};

#[test]
fn a_close_job_that_pushed_nothing_ends_the_change_with_no_change() {
    let mut d = deploy_closing();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.close_settles_nothing(goal);
    d.run_until_quiet();
    let closer = *d.children(goal).last().expect("the goal's closer");
    let close = d.children(closer)[0];
    let view = d.task(close);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the close change ended done: {view:?}");
    let result = String::from_utf8_lossy(&view.result.expect("the close change's result")).into_owned();
    assert!(result.contains("Nothing to settle."), "{result}");
    assert_eq!(d.file(b"main", b"status"), None, "no commit of the close landed");
}
