//! Someone pushes to a goal change's branch while its landing waits: the change holds, naming the move, and once
//! released it is reviewed again at the new head and lands with the pushed file.
//! A port of `direct_change.rs`'s `a_moved_direct_branch_holds_then_releases_to_gating_at_the_new_head`.
//!
//! The port drops the forge's hint of the move, the hold's cause, the change's last head and the pull traffic at
//! either head. The move comes while the landings are held, so the drift is found as the landing goes on.
use temper_engine_kit::{Ask, GOAL, deploy};

#[test]
fn a_moved_direct_branch_holds_then_lands_at_the_new_head() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    d.hold_landings(true);
    d.run_until_quiet();
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    let branch = d.branch_of(change).expect("the change's branch");
    d.push(&branch, "moved.md", "external push");
    d.hold_landings(false);
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("branch moved"), "the hold names the move: {words}");
    assert_eq!(d.file(b"main", b"moved.md"), None, "nothing landed over the move");
    d.release(change);
    d.run_until("the goal lands", |d| d.task(goal).done);
    assert!(d.task(change).done, "the released change landed: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()));
    assert_eq!(d.file(b"main", b"moved.md").as_deref(), Some(b"external push".as_slice()), "the new head landed");
    assert_eq!(d.pulls().len(), 1, "the goal's pull alone");
}
