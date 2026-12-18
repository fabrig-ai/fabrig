//! A producer that pushes its head and then fails holds its change in its words, with the head kept on the
//! branch and no pull opened; released, the change makes a fresh producer, and it lands.
//!
//! A port of `producer_failure.rs`'s `a_producer_that_delivers_then_fails_holds_at_producing`,
//! `a_released_failed_producer_with_a_head_makes_a_fresh_one` and
//! `an_unchecked_producer_head_is_retained_without_a_merge_or_pull_request`.
//!
//! The port drops the hold's source and state, the read the ending waits for, the writer slot, the count of
//! producers and the fresh producer's own file and title: it reads the hold's words, the branch and the pulls as
//! the forge shows them, and the file in main once the change lands. The unchecked head's commit message decides
//! nothing the page shows, so its variant is the same story.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

const REASON: &str = "out of turns after pushing partial work";

#[test]
fn a_producer_that_pushes_then_fails_holds_and_its_release_makes_a_fresh_one() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.next(Who::Charter("implementer"), Act::FailAfterPush(REASON));
    d.run_until_quiet();
    let [first] = d.children(change)[..] else { panic!("one producer: {:?}", d.children(change)) };
    let hold = d.task(change).hold.expect("the failed producer holds its change");
    assert!(String::from_utf8_lossy(&hold).contains(REASON), "the hold has the producer's words");
    let branch = d.branch_of(change).expect("the change's branch");
    assert_eq!(d.file(&branch, b"first.md").as_deref(), Some(b"one".as_slice()), "the pushed head is kept");
    assert_eq!(d.pulls(), [], "no pull was opened");
    assert_eq!(d.file(b"main", b"first.md"), None, "main has not got the file");
    d.release(change);
    d.run_until_quiet();
    assert!(d.children(change).iter().any(|task| *task > first), "the release made a fresh producer");
    let view = d.task(change);
    assert!(view.done && view.hold.is_none(), "the released change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
