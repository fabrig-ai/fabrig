//! A goal's change whose producer failed is held; once released, it makes a fresh producer, and the goal that
//! asked for it hears the change land.
//! A port of `reviews.rs`'s `a_released_change_makes_a_fresh_producer_and_its_requester_hears_it_land`.
//!
//! The port drops the fresh producer's charter and spec equalling the first's and the count of tasks the change
//! made: it reads the change's tasks, the file in main and the goal, which ends done once its change lands.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, GOAL, Who, deploy};

#[test]
fn a_released_failed_producer_makes_a_fresh_one_and_its_requester_hears_it_land() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.next(Who::Charter("implementer"), Act::Fail("cannot finish the files"));
    d.run_until_quiet();
    let [change] = d.children(goal)[..] else { panic!("the goal's change: {:?}", d.children(goal)) };
    let [first] = d.children(change)[..] else { panic!("one producer: {:?}", d.children(change)) };
    assert!(d.task(change).hold.is_some(), "the failed producer holds its change");
    d.release(change);
    d.run_until_quiet();
    let tasks = d.children(change);
    assert!(tasks.iter().any(|task| *task > first), "the release made a fresh producer: {tasks:?}");
    let view = d.task(change);
    assert!(view.done && view.hold.is_none(), "the released change landed: {view:?}");
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()));
    let view = d.task(goal);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the goal heard its change land and ended: {view:?}");
}
