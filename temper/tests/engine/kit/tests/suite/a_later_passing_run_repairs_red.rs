//! A change that landed red is cleared when a later run passes the tests blamed on it, and its result says so.
//! A port of `tiers.rs`'s `a_later_run_passing_the_blamed_tests_repairs_red` and
//! `a_repaired_result_names_the_run_that_passed_its_failures`.
//!
//! The port drops the dispatches, the red panel and the tier task's words. It keeps the story: while the repair
//! has not been judged the red change stays unended; the repair's own run clears both, and the two results name it
//! in their own words.
use temper_engine_kit::{Ask, CHANGE, FAILING, PASSING, deploy_tiered};

#[test]
fn a_later_passing_run_repairs_red() {
    let mut d = deploy_tiered();
    let red = d.work(&CHANGE, Ask::words("Add tests").file("failures", FAILING));
    d.run_until_quiet();
    d.play_tier_runs();
    let repair = d.work(&CHANGE, Ask::words("Mend them").file("failures", PASSING));
    d.run_until_quiet();
    assert!(!d.task(red).done, "red survives until the repair run judges");
    d.play_tier_runs();
    assert!(d.task(red).done && d.task(repair).done, "the repair run cleared both");
    let red_words = String::from_utf8_lossy(&d.task(red).result.expect("cleared")).into_owned();
    let repair_words = String::from_utf8_lossy(&d.task(repair).result.expect("cleared")).into_owned();
    assert!(red_words.contains("Cleared by slow run 3, which passed the failures blamed on it."), "{red_words}");
    assert!(repair_words.contains("Cleared by slow run 3."), "{repair_words}");
}
