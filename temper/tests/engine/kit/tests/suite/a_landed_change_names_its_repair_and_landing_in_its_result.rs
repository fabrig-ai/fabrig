//! A change that was red on CI, repaired and landed says so in its result: the landing, the repair, the report
//! of its producer and its review.
//! A port of `result.rs`'s `the_csv_changes_requester_reads_the_failed_context_repair_and_approved_review_whole`
//! and `a_landed_change_carries_its_successful_repairs_report`.
//!
//! The port drops the CSV fixture, the exact lines, their count and the commit ids, and the report sizes the
//! world checks against the result bound. It keeps what a person reads: the result names the pull that merged
//! into main, the failed check that was repaired and the repair that passed, and the producer's report as
//! historical.
use temper_engine_kit::{Ask, CHANGE, deploy};

#[test]
fn a_landed_change_names_its_repair_and_landing_in_its_result() {
    let mut d = deploy();
    let change = d.work(&CHANGE, Ask::words("Add a file").file("first.md", "one"));
    d.ci_fails(change, 1);
    d.run_until_quiet();
    let view = d.task(change);
    assert!(view.done, "the change ended done: {:?}", view.phase);
    let result = view.result.expect("the change has its result");
    let words = String::from_utf8_lossy(&result);
    let landed = words.find("Landed: pull request #1 merged into main as ").expect("the result names its landing");
    let repairs = words.find("repairs: 1: CI failed: build").expect("the result names the failed check it repaired");
    let repair = words.find("successful repair task ").expect("the result names the repair that passed");
    let report = words.find("Producer report (historical; before repairs):").expect("the result keeps the report");
    assert!(landed < repairs && repairs < repair && repair < report, "in this order: {words}");
    assert!(words.contains("reviews: approved at "), "the result names the review: {words}");
    assert!(!words.contains("bytes cut"), "the requester reads it whole: {words}");
}
