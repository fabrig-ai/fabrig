//! The producer of a change that started early fails after it pushed: the change waits for its dependency with
//! no hold and no pull, and once the dependency lands the next producer takes up the work and lands it at the tip.
//! A port of `early_start.rs`'s `a_failed_early_producer_waits_and_the_next_merges_the_landing_tip`.
//!
//! The port drops the goal's branch, the engine's once rule (`Early::Spent`) and the landing proof of the failed
//! attempt, and the next producer's merge of the landing tip into the failed producer's branch. It keeps what a
//! person sees: the change is not held and asks no one, the dependency lands, and the change lands after it with
//! both files in main.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_failed_early_producer_waits_and_the_next_lands_at_the_tip() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("Add A").file("a.md", "A"));
    d.next(Who::Task(first), Act::PushChecked);
    d.next(Who::Task(first), Act::Wait);
    let second = d.work(&CHANGE, Ask::words("Add B").file("b.md", "B").after(&[first]));
    d.next(Who::Task(second), Act::FailAfterPush("A still has stubs"));
    d.run_until_quiet();
    let waiting = d.task(second);
    assert_eq!(waiting.hold, None, "the change waits without a hold: {waiting:?}");
    assert!(!waiting.done && waiting.result.is_none());
    assert_eq!(d.needs(), [], "nothing is asked of the person");
    assert!(d.pulls().is_empty(), "no pull opens while the dependency is at work");
    let failed = d.children(second)[0];
    assert!(!d.task(failed).done, "the early producer ended failed: {:?}", d.task(failed).result);
    d.go_on(first);
    d.run_until_quiet();
    assert!(d.task(first).done, "the dependency ended done: {:?}", d.task(first).result);
    assert!(d.task(second).done, "the change ended done: {:?}", d.task(second).result);
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"A".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"B".as_slice()));
    assert!(d.children(second).len() > 1, "a new producer made the change after the dependency landed");
}
