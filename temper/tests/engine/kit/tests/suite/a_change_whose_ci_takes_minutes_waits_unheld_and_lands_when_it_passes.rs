//! A change whose CI has not reported for a few minutes is not held, nothing lands, and the change lands once CI
//! passes.
//!
//! A port of `forge_routes.rs`'s `a_change_whose_ci_takes_minutes_lands_without_being_held`: its three virtual
//! minutes of pending CI, then a green verdict. The port reads the change's page and main, not its state rows.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Ask, CHANGE, Duration, deploy};

#[test]
fn a_change_whose_ci_takes_minutes_waits_unheld_and_lands_when_it_passes() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.run_until_ci_silent(change);
    d.run_until_quiet();
    d.pass(Duration::from_secs(180));
    let view = d.task(change);
    assert_eq!(view.hold, None, "slow CI is waited for, never held: {:?}", view.phase);
    assert!(!view.done, "pending CI cannot land the change");
    assert_eq!(d.file(b"main", b"first.md"), None, "nothing is in main yet");
    d.ci_green(change);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended) && view.done, "the change landed: {view:?}");
    assert_eq!(d.file(b"main", b"first.md").as_deref(), Some(b"one".as_slice()), "its file is in main");
}
