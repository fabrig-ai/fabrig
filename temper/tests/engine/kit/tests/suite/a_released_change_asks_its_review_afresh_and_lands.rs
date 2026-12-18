//! A change held for three failed reviews, once released, asks its review afresh at the same head and counts its
//! tries anew: one more failure is asked again, not held, and the next approval lands the change.
//! A port of `reviews.rs`'s `a_released_change_asks_its_review_afresh` and
//! `a_released_change_counts_its_review_tries_anew`.
//!
//! The port drops the gate's failure counts and the pinned head of the fresh review's spec: it reads the
//! reviews the change asks, its page and the file in main.
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_released_change_asks_its_review_afresh_and_lands() {
    let mut d = deploy();
    for reason in ["cannot read the pull", "cannot judge the diff", "still cannot read", "cannot read again"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.run_until_quiet();
    assert!(d.task(change).hold.is_some(), "three failed reviews hold the change");
    assert_eq!(d.children(change).len(), 4, "a producer and three reviews: {:?}", d.children(change));
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
    d.release(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(
        view.hold.is_none() && view.done,
        "the fourth failure is asked again, and the next review lands it: {view:?}"
    );
    assert_eq!(d.children(change).len(), 6, "two more reviews: {:?}", d.children(change));
    assert_eq!(d.file(b"main", b"fix.md").as_deref(), Some(b"fixed".as_slice()));
}
