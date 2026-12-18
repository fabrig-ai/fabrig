//! A task made to wait for two others and then for one of them waits for that one alone: the other's cancelling
//! does not touch it, and it goes on to land once the one it kept lands.
//!
//! A port of `added_deps.rs`'s `removing_one_dependency_preserves_the_other` and
//! `removing_a_dependency_detaches_its_later_cancellation`.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn removing_one_of_two_dependencies_keeps_the_other() {
    let mut d = deploy();
    let removed = d.work(&CHANGE, Ask::words("Removed").file("removed.md", "one"));
    let kept = d.work(&CHANGE, Ask::words("Kept").file("kept.md", "two"));
    d.next(Who::Task(removed), Act::Wait);
    d.next(Who::Task(kept), Act::Wait);
    let report = d.work(&CHANGE, Ask::words("Report").file("report.md", "three"));
    d.try_depend(report, &[removed, kept]).expect("two dependencies");
    d.try_depend(report, &[kept]).expect("the first removed");
    d.run_until_quiet();
    d.cancel(removed);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"report.md"), None, "the report still waits for the one it kept");
    d.resume(kept);
    d.run_until_quiet();
    assert!(d.task(kept).done && d.task(report).done, "the kept dependency landed, and then the report");
    assert_eq!(d.file(b"main", b"report.md").as_deref(), Some(b"three".as_slice()));
}
