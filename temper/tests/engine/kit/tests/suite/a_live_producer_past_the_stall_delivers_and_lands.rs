//! A producer still running past the stall bound does not hold its change; its result opens the change's pull and
//! the change lands.
//!
//! A port of `live_delegate.rs`'s `a_live_producer_past_the_stall_delivers_its_change` (its two cases, with and
//! without a dependency) and `stall_hold.rs`'s `a_live_producer_is_not_held_past_the_stall`. The port drops the
//! observation of the deadline's first step and the row's pull and head: it reads the change's page before and
//! after the producer's result, and the file in main. The dependency case is told by
//! `a_change_waits_while_its_producer_runs_then_stalls_once_it_ends`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHANGE, Duration, Who, deploy};

#[test]
fn a_live_producer_past_the_stall_delivers_and_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("slow.md", "late"));
    d.next(Who::Task(change), Act::Wait);
    d.run_until_quiet();
    let stall = d.world().env.limits.forge.change_policy.stall;
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    assert_eq!(d.task(change).hold, None, "a live producer does not stall its change");
    d.resume(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"slow.md").as_deref(), Some(b"late".as_slice()), "its file is in main");
}
