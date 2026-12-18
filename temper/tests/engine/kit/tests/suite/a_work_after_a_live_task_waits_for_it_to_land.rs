//! A goal started after a change that still runs waits on it, listed once however often it is named, and goes on
//! to land once that change has ended; one started after an ended change does not wait.
//!
//! A port of `work.rs`'s `work_starts_keep_after_order_once_and_wait_only_on_live_tasks`. The port drops the
//! person-answered prerequisites and the order of the listed dependencies: the first change is the one still
//! running, and the second work, a goal, names it twice. The order and the once are
//! `a_start_keeps_its_after_order_and_names_each_task_once`'s, in the ways crate.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, GOAL, Who, deploy};

#[test]
fn a_work_after_a_live_task_waits_for_it_to_land() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("First").file("first.md", "one"));
    d.next(Who::Task(first), Act::Wait);
    let second = d.work(&GOAL, Ask::words("Second").file("second.md", "two").after(&[first, first]));
    d.run_until_quiet();
    let phase = d.task(second).phase;
    let PhaseLine::Waiting { dependencies, .. } = phase else { panic!("the second goal waits: {phase:?}") };
    assert_eq!(dependencies.as_slice(), &[first], "it waits on the first change, listed once");
    assert!(d.children(second).is_empty(), "it has made no change yet");
    assert_eq!(d.file(b"main", b"second.md"), None);
    d.resume(first);
    d.run_until_quiet();
    assert!(d.task(first).done && d.task(second).done, "both landed");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"two".as_slice()));
    let third = d.work(&GOAL, Ask::words("Third").file("third.md", "three").after(&[first]));
    d.run_until_quiet();
    assert!(d.task(third).done, "a goal after an ended change is not made to wait for it");
}
