//! A repair its person cancels holds its change, saying so; released, the change asks for another repair and
//! lands. A cancelled producer holds its change the same way.
//!
//! A port of `repair_cancel.rs`'s `a_cancelled_repair_holds_saying_it_was_cancelled`,
//! `a_released_cancelled_repair_asks_again_at_a_head_still_failing` and `a_cancelled_producer_says_it_was_cancelled`.
//! The port drops the empty reason (the cancel of a task always carries one), the change's cause and state, and
//! the repair counts: it reads the hold's words as the page shows them, a task made after the cancelled repair,
//! and the file in main once the new repair's head passes.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_cancelled_repair_holds_saying_so_and_released_repairs_again() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.next(Who::Task(change), Act::Deliver(vec![("first.md", "one")]));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    let [_producer, repair] = d.children(change)[..] else {
        panic!("a producer and a repair: {:?}", d.children(change))
    };
    d.cancel(repair);
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    let said = format!("its repair, task {repair}, was cancelled: stop this work");
    assert!(words.contains(&said), "the hold says the repair was cancelled: {words}");
    d.release(change);
    d.run_until_quiet();
    assert!(d.children(change).iter().any(|task| *task > repair), "the release asked for another repair");
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}

#[test]
fn a_cancelled_producer_holds_saying_so() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    let [producer] = d.children(change)[..] else { panic!("a producer: {:?}", d.children(change)) };
    d.cancel(producer);
    d.run_until_quiet();
    let hold = d.task(change).hold.expect("the change is held");
    let words = String::from_utf8_lossy(&hold);
    let said = format!("its producer, task {producer}, was cancelled: stop this work");
    assert!(words.contains(&said), "the hold says the producer was cancelled: {words}");
}
