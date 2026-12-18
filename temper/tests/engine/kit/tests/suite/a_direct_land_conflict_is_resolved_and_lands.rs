//! A goal change whose file the goal's branch has since changed differently conflicts as it lands: a resolution
//! run merges the branch in, and the change lands with its own file.
//! A port of `direct_change.rs`'s `a_direct_land_conflict_resolves_then_lands_the_new_head`.
//!
//! The port drops the land job's answer, the merge job's checkout, the resolution's count and the member's head
//! and trailers. The owner's push to the goal's branch is outside the goal, so the goal also holds for it, and a
//! release lets it land what the change kept. What a person sees of the change is read off its page: it ended done
//! in two producer runs and landed squashed, and its file is in main.
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

#[test]
fn a_direct_land_conflict_is_resolved_and_lands() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("first.md", "one"));
    d.hold_landings(true);
    d.run_until_quiet();
    let change = d.children(goal).into_iter().find(|child| d.task(*child).recipe.is_some()).expect("the change");
    d.next(Who::Task(change), Act::Leave);
    let branch = d.branch_of(goal).expect("the goal's branch");
    d.push(&branch, "first.md", "the owner");
    d.hold_landings(false);
    d.run_until("the change ends", |d| d.task(change).done);
    let words = String::from_utf8_lossy(&d.task(change).result.expect("a result")).into_owned();
    assert!(words.contains("Landed: squashed into"), "{words}");
    let runs: usize = d.children(change).into_iter().map(|child| d.runs(child)).sum();
    assert_eq!(runs, 2, "a producer and a resolution ran");
    d.release(goal);
    d.run_until("the goal lands", |d| d.task(goal).done);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "the change kept its file");
}
