//! A red no goal owns, an outside push to main, is the project triager's finding, as `red_findings.rs` has it.
//! A port of `an_outside_landings_red_is_the_project_triagers_finding`.
//!
//! The port drops the finding's signature, blame, body words and news text, which the step crates decide, and
//! the wait that no second finding is filed. It keeps the story: the push is judged red and the triager holds
//! one new finding.
use temper_engine_kit::{FAILING, FindingState, Holder, deploy_triaged};

#[test]
fn an_outside_landings_red_becomes_the_triagers_finding() {
    let mut d = deploy_triaged();
    assert!(d.findings().is_empty(), "no finding before the push");
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!(finding.state, FindingState::New);
    assert!(matches!(finding.owner, Holder::Task(_)), "the triager holds it: {finding:?}");
}
