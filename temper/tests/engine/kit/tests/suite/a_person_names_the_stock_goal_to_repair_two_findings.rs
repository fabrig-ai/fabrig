//! A person names the stock goal to repair two findings at once: one goal lands the repair and both findings clear.
//! A port of `red_findings/repairs/ways.rs`'s `a_person_names_the_stock_goal_for_two_findings_without_a_triager_grant`.
//!
//! The port drops the goal row's recipe, flags, funder, holdings and spec words and the findings' routed rows,
//! which the step tests of `temper-engine-domain-forge` keep. It keeps the story a person sees: two reds are
//! findings, the goal they name is made by the stock `goal` way, and it lands the repair in main.
use temper_engine_kit::{FAILING, PASSING, deploy_triaged};

#[test]
fn a_person_names_the_stock_goal_to_repair_two_findings() {
    let mut d = deploy_triaged();
    // The second landing adds a failing test, so each red is a finding of its own.
    for failing in ["suite.alpha\n", FAILING] {
        d.push(b"main", "failures", failing);
        d.run_until_quiet();
        d.play_tier_runs();
    }
    assert_eq!(d.findings().len(), 2, "two findings");
    let goal = d.repair_findings(&[1, 2], "Fix the shared problem", "goal");
    assert_eq!(d.task(goal).recipe.as_deref(), Some(b"goal".as_slice()), "the stock goal was made");
    d.play_tier_runs();
    d.play_tier_runs();
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull, the goal's: {pulls:?}") };
    assert!(pull.merged.is_some(), "the repair landed");
    assert_eq!(d.file(b"main", b"failures").as_deref(), Some(PASSING.as_bytes()), "the repair is in main");
    assert!(d.findings().is_empty(), "the passing run cleared both findings");
}
