//! A change whose spend is below a run's reserve holds for its budget when its review is due, naming the spend
//! and the ways on, with its pull open and no unfunded reviewer made.
//! A port of `reviews.rs`'s `a_review_without_spend_holds_for_budget_before_delegating` and
//! `a_change_below_a_runs_reserve_holds_naming_it`.
//!
//! The port drops the hold's revisions, the requester's inbox and the original's cut between the producer's
//! end and its first review: the kit's person cannot amend a spend below what a running producer has reserved,
//! so the change is held at the review a release asks for again, which reads the same. It reads the page's phase
//! and hold words, the pull and the tasks the change made.
use temper_engine_kit::{Act, Allow, Ask, Budgets, CHANGE, Who, deploy};

#[test]
fn a_review_without_spend_holds_for_budget() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    for reason in ["cannot read the pull", "cannot judge the diff", "still cannot read"] {
        d.next(Who::Charter("reviewer"), Act::Fail(reason));
    }
    let change = d.work(&CHANGE, Ask::words("Small fix").file("fix.md", "fixed").budget(40_000));
    d.run_until_quiet();
    let before = d.task(change);
    assert!(before.hold.is_some(), "three failed reviews hold the change");
    d.allow(change, Allow { spend: Some(before.budget - before.left + 1), ..Allow::default() });
    d.release(change);
    d.run_until_quiet();
    let view = d.task(change);
    let hold = view.hold.expect("the change is held for its budget");
    let words = String::from_utf8_lossy(&hold);
    for said in ["spend is below a run's reserve", "task cancel", "ask afresh", "bare release holds again"] {
        assert!(words.contains(said), "the hold lacks {said:?}: {words}");
    }
    assert_eq!(d.pulls().len(), 1, "the pull is open");
    assert!(d.pulls().iter().all(|pull| pull.merged.is_none()), "nothing merged");
    assert_eq!(d.children(change).len(), 4, "a producer and three reviews, no more: {:?}", d.children(change));
    assert_eq!(d.file(b"main", b"fix.md"), None, "nothing landed");
}
