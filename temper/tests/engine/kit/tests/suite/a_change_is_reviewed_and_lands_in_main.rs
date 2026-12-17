//! A change is written, reviewed and lands in main by a merged pull.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_change_is_reviewed_and_lands_in_main() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("change.md", "words"));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"change.md").as_deref(), Some(b"words".as_slice()));
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull: {pulls:?}") };
    assert_eq!(pull.base.as_ref(), b"main");
    assert!(pull.merged.is_some(), "the pull merged");
}
