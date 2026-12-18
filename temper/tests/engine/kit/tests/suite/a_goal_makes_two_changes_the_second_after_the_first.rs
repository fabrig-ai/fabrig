//! A change that waits for another is made only once the first has landed, and so builds on it.
//! A port of `goal_changes.rs`'s `a_goal_makes_two_changes_into_its_branch_the_second_after_the_first`.
//!
//! The port drops the goal's own call (the kit's goal starts one change for each file, none after another) and
//! the two changes' landing in the goal's branch, their reports in the goal's inbox, and the squash's ancestry
//! checks. It keeps the order: the second change's work starts on main with the first's file, so
//! that both files land and the second's pull holds the first's merge.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_goal_makes_two_changes_the_second_after_the_first() {
    let mut d = deploy();
    let first = d.work(&CHANGE, Ask::words("Add A").file("a.md", "A"));
    let second = d.work(&CHANGE, Ask::words("Add B").file("b.md", "B").after(&[first]));
    d.run_until_quiet();
    assert!(d.task(first).done, "the first change ended done: {:?}", d.task(first).result);
    assert!(d.task(second).done, "the second change ended done: {:?}", d.task(second).result);
    assert_eq!(d.file(b"main", b"a.md").as_deref(), Some(b"A".as_slice()));
    assert_eq!(d.file(b"main", b"b.md").as_deref(), Some(b"B".as_slice()));
    let pulls = d.pulls();
    let [a, b] = pulls.as_slice() else { panic!("two pulls: {pulls:?}") };
    let merged = a.merged.expect("the first pull merged");
    assert!(b.commit > merged, "the second change's work began on main with the first merged");
}
