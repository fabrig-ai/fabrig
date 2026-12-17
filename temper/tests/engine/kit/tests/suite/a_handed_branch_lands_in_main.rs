//! A branch a person pushes is handed to the stock `land` way, and its one file lands in main.
//!
//! New: the domain world's hand-in stories look at the opened pull, the handed source and that no agent
//! produced the change (`restored_starts.rs`); this one asks only what a person sees, that the work is done and
//! the file is in main.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, LAND, deploy};

#[test]
fn a_handed_branch_lands_in_main() {
    let mut d = deploy();
    let task = d.work(&LAND, Ask::words("Land the docs").branch("docs/pushed").file("docs/example.md", "Corrected"));
    d.run_until_quiet();
    let view = d.task(task);
    assert!(matches!(view.phase, PhaseLine::Ended), "the landing ended: {:?}", view.phase);
    assert!(view.done, "the landing ended done: {:?}", view.result);
    assert_eq!(d.file(b"main", b"docs/example.md").as_deref(), Some(b"Corrected".as_slice()));
}
