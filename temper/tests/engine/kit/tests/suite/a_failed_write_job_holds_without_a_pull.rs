//! A write job that fails every time it is tried holds its change, naming the failure, with no pull opened.
//! A port of `written.rs`'s `a_failed_write_job_holds_its_change_without_opening_a_pull_request`.
//!
//! The port drops the change row's `Held` cause and the one job child the retries share: the page's hold shows
//! the failure.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Duration, Who, deploy_writing};

#[test]
fn a_failed_write_job_holds_without_a_pull() {
    let mut d = deploy_writing();
    let retries = d.world().env.limits.tasks.retries.run.retries;
    let change = d.write_ways(&["change"], Some("change"), &[]);
    for _ in 0..=retries {
        d.next(Who::Task(change), Act::Fail("could not write a file"));
    }
    d.run_until_quiet();
    // Each retry waits out its backoff.
    d.pass(Duration::from_secs(3600));
    let view = d.task(change);
    assert!(matches!(view.phase, PhaseLine::Held { .. }), "the change is held: {:?}", view.phase);
    let hold = view.hold.expect("the hold has its words");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("could not write a file"), "the hold names the failure: {words}");
    assert!(d.pulls().is_empty(), "no pull is opened: {:?}", d.pulls());
}
