//! A goal's two changes, both ready while the landings wait, land together below the goal: neither is in the goal's
//! branch before, both are after, and the goal then lands both files in main with one pull.
//! A port of `direct_change.rs`'s `two_direct_changes_land_in_turn_with_member_messages_and_branch_results`.
//!
//! The port drops the land requests' tips and member fields, the commit messages' trailers, the forge's compare
//! reads and the pull traffic. It keeps the changes' pages: each says it landed squashed into the same branch.
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn two_direct_changes_land_in_one_turn() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add two files").file("first.md", "one").file("second.md", "two"));
    d.hold_landings(true);
    d.run_until_quiet();
    let changes: Vec<u64> = d.children(goal).into_iter().filter(|child| d.task(*child).recipe.is_some()).collect();
    assert_eq!(changes.len(), 2, "a change for each file");
    assert!(changes.iter().all(|change| !d.task(*change).done), "neither lands while the landings wait");
    d.hold_landings(false);
    d.run_until("the goal lands", |d| d.task(goal).done);
    let mut branches = Vec::new();
    for change in changes {
        let view = d.task(change);
        assert!(view.done, "the change ended done: {:?}", view.result);
        let words = String::from_utf8_lossy(&view.result.expect("a result")).into_owned();
        let line = words.lines().find(|line| line.starts_with("Landed: squashed into ")).expect("a landing line");
        branches.push(line.split(" as ").next().expect("a branch").to_owned());
    }
    assert_eq!(branches[0], branches[1], "both landed in the goal's branch");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"second.md").as_deref(), Some(b"two".as_slice()));
    assert_eq!(d.pulls().len(), 1, "the goal's pull alone");
}
