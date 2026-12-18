//! A write job that finds the ways already written ends its change done, with no pull opened and main as it was.
//! A port of `written.rs`'s `an_unchanged_write_job_ends_without_a_pull_request`.
//!
//! The port drops the change row's `NoChange` state: the page's phase and the forge's pulls show it.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Who, deploy_writing};

#[test]
fn an_unchanged_write_job_ends_without_a_pull() {
    let mut d = deploy_writing();
    let main = d.tip(b"main");
    let change = d.write_ways(&["change"], Some("change"), &[]);
    d.next(Who::Task(change), Act::NoChange("the ways are written"));
    d.run_until_quiet();
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Ended), "the change ended: {:?}", view.phase);
    assert!(d.pulls().is_empty(), "no pull is opened: {:?}", d.pulls());
    assert_eq!(d.tip(b"main"), main, "main is as it was");
}
