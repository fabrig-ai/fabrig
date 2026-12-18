//! A task cannot be made to wait for one that has been cancelled: the amendment is refused naming it, and the task
//! waits for nothing.
//!
//! A port of `added_deps.rs`'s `a_cancelled_dependency_is_refused_by_name`. The port drops the failed dependency
//! (the kit has no change that ends failed: a failed producer holds it), which is the jig tasks world's
//! `an_already_failed_or_cancelled_dependency_is_refused_naming_it` with this one.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_cancelled_dependency_is_refused_by_name() {
    let mut d = deploy();
    let waiting = d.work(&CHANGE, Ask::words("Waiting").file("waiting.md", "words"));
    let cancelled = d.work(&CHANGE, Ask::words("Cancelled").file("cancelled.md", "words"));
    d.next(Who::Task(waiting), Act::Wait);
    d.next(Who::Task(cancelled), Act::Wait);
    d.run_until_quiet();
    d.cancel(cancelled);
    d.run_until_quiet();
    let refused = d.try_depend(waiting, &[cancelled]).expect_err("a cancelled dependency is refused");
    assert!(refused.contains(&format!("dependency: {cancelled}")) && refused.contains("Cancelled"), "{refused}");
    assert!(d.task(waiting).hold.is_none(), "the task goes on, waiting for nothing");
}
