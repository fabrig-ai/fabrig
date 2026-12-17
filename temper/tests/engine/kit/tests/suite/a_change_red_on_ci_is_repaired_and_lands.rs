//! A change whose first head fails CI is repaired and lands in main, as `repair_green.rs` has it.
//!
//! The port drops what the kit does not look at: the repair's brief and its retries, the green head that
//! cancels a repair in flight, and the fixture's exact CI words. It keeps the story: red, a repair, green, landed.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_red_on_ci_is_repaired_and_lands() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
    assert_eq!(d.file(b"main", format!("kit/{change}.fix").as_bytes()).as_deref(), Some(b"fixed".as_slice()));
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert!(pull.merged.is_some(), "the pull merged");
    let [failed] = d.failed_ci() else { panic!("one head failed: {:?}", d.failed_ci()) };
    assert_ne!(*failed, pull.commit, "the merged pull's head is not the one that failed");
}
