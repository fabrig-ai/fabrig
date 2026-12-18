//! A change waiting for another starts once that one's producer has reported a checked head, before it lands,
//! and lands after it.
//! A port of `early_start.rs`'s `a_dependent_change_starts_early_on_its_dependencys_pushed_head`.
//!
//! The port drops the goal's branch and its two squash landings, the start commit's merge parents, the
//! outstanding check that keeps the dependency's pull pending and the merge count: the changes land in main. It
//! keeps what a person sees: the dependent's pull opens while its dependency's producer is still at work, nothing
//! lands in main until the dependency has, and the dependency's merge comes first.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_dependent_change_starts_early_and_lands_after_its_dependency() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("Add A").file("a.md", "A"));
    d.next(Who::Task(first), Act::PushChecked);
    d.next(Who::Task(first), Act::Wait);
    let second = d.work(&CHANGE, Ask::words("Add B").file("b.md", "B").after(&[first]));
    d.run_until_quiet();
    let second_branch = d.branch_of(second).expect("the dependent has a branch");
    let pulls = d.pulls();
    let [early] = pulls.as_slice() else { panic!("the dependent's pull alone is open: {pulls:?}") };
    assert_eq!(early.head.as_ref(), second_branch.as_ref(), "the dependent's pull opened before its dependency's");
    assert!(early.merged.is_none(), "the dependent waits for its dependency to land");
    assert!(!d.task(first).done && !d.task(second).done);
    assert_eq!(d.file(b"main", b"a.md"), None);
    assert_eq!(d.file(b"main", b"b.md"), None);
    d.go_on(first);
    d.run_until_quiet();
    assert!(d.task(first).done, "the dependency ended done: {:?}", d.task(first).result);
    assert!(d.task(second).done, "the dependent ended done: {:?}", d.task(second).result);
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"A".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"B".as_slice()));
    let pulls = d.pulls();
    let merged = |task| {
        let branch = d.branch_of(task).expect("the change has a branch");
        pulls.iter().find(|pull| pull.head == branch).and_then(|pull| pull.merged)
    };
    let (dependency, dependent) = (merged(first), merged(second));
    assert!(dependency.is_some() && dependency < dependent, "the dependency merged first: {pulls:?}");
}
