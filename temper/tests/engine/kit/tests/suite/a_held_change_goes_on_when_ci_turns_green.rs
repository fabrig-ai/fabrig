//! A change held after its repair was cancelled goes on, with no one's release, once CI turns green at its head.
//!
//! A port of `repair_green.rs`'s `a_cancelled_repair_goes_on_when_ci_passes`; the hold kinds of the others are
//! step tests of `temper-engine-domain-forge-change` (see the commit). The port drops the allowance and release
//! bookkeeping, the history row and the poll timing. It reads what the person sees: the hold, then none, and the
//! change in main without a second repair's fix.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, D, Who, deploy};

fn held_for_its_cancelled_repair() -> (D, u64) {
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
    assert!(d.task(change).hold.is_some(), "the change is held for its cancelled repair");
    (d, change)
}

#[test]
fn a_held_change_goes_on_when_ci_turns_green() {
    let (mut d, change) = held_for_its_cancelled_repair();
    d.ci_green(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert_eq!(view.hold, None, "green CI ended the hold");
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
    assert_eq!(d.file(b"main", format!("kit/{change}.fix").as_bytes()), None, "no second repair pushed a fix");
}
