//! The home's ways, written by a job, open a change that waits for its owner's sign-off and lands in main.
//! A port of `written.rs`'s `a_first_write_job_survives_restart_and_lands_with_its_owners_sign_off`.
//!
//! The port drops the write request's parameters, the pull's title and body, the comparison of the written tree
//! against the checkout, the landed method's home revision and the files kept beside the ways: the world's
//! `written` tests decide those.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{NeedKind, deploy_writing};

#[test]
fn a_written_change_lands_with_its_owners_sign_off() {
    let mut d = deploy_writing();
    let change = d.write_ways(&["change"], Some("change"), &[]);
    d.run_until_quiet();
    assert!(!d.task(change).done, "the change waits for its owner");
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task != change && need.kind == NeedKind::Card).expect("the sign-off");
    assert_eq!(d.file(b"main", b".temper/ways.toml"), None, "nothing is in main before the sign-off");
    let owner = d.owner();
    d.sign_off(owner, need).expect("the owner signs off");
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(view.done, "the change landed: {:?}", view.result);
    assert!(d.file(b"main", b".temper/ways.toml").is_some(), "the written ways are in main");
    assert!(d.file(b"main", b".temper/ways/change.toml").is_some());
}
