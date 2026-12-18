//! A change cleared by a run of the after-landing tier says so in its result, before the words of its landing.
//! A port of `tiers.rs`'s `a_cleared_chat_result_names_its_tier_run`.
//!
//! The port drops the delivery of the result to the requester and the ctl document read after a restart, which
//! the world's `a_cleared_result_reaches_its_requester_and_the_ctl_document_after_restart` keeps. It keeps the
//! words of the result a person reads: the run that cleared the change, in the second place of the tier's runs
//! (the baseline's was the first), and that this comes before where it landed.
use temper_engine_kit::{Ask, CHANGE, deploy_tiered};

#[test]
fn a_cleared_result_names_its_tier_run() {
    let mut d = deploy_tiered();
    let change = d.work(&CHANGE, Ask::words("Small fix").file("file", "small fix"));
    d.run_until_quiet();
    d.play_tier_runs();
    let result = d.task(change).result.expect("the change has its result");
    let words = String::from_utf8_lossy(&result);
    let cleared = words.find("Cleared by slow run 2.").expect("the result names the run that cleared it");
    let landed = words.find("Landed:").expect("the result names the landing");
    assert!(cleared < landed, "the clearing comes before the landing: {words}");
}
