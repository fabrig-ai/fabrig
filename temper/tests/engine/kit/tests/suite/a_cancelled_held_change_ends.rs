//! A change held for its failed reviews, cancelled by its person, ends: it no longer holds and nothing lands.
//! A port of `reviews.rs`'s `a_cancelled_held_change_ends_its_panel`, `a_cancelled_change_held_for_repairs_ends_its_panel`,
//! `a_cancelled_change_with_a_declined_approval_ends_its_panel` and
//! `a_cancelled_change_with_a_moved_branch_ends_its_panel`.
//!
//! The port tells one hold, the failed reviews': the original restored a row of each other cause by hand, and
//! the person's cancel of a held change is the same act whatever held it. It drops the retained panel's step,
//! and reads the page: the change ended, not done, and no pull merged.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Who, deploy};

#[test]
fn a_cancelled_held_change_ends() {
    let mut d = deploy();
    for _ in 0..3 {
        d.next(Who::Charter("reviewer"), Act::Fail("cannot read the pull"));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed"));
    d.run_until_quiet();
    assert!(d.task(change).hold.is_some(), "the change is held");
    d.cancel(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(!view.done && view.hold.is_none(), "it ended cancelled, with no hold: {view:?}");
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
    assert!(d.pulls().iter().all(|pull| pull.merged.is_none()), "no pull merged");
    assert!(d.needs().iter().all(|need| need.task != change), "Needs you lacks the ended change");
}
