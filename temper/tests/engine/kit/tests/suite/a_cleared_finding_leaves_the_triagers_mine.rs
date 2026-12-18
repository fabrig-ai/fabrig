//! A red cleared by a passing run is no longer in the triager's mine; a later red is its new finding.
//! A port of `findings_cleared.rs`'s `a_cleared_finding_is_not_in_its_triagers_mine_tool_list`.
//!
//! The port drops the seeded rows and the findings document a person reads, which the world's
//! `a_cleared_finding_is_not_in_its_triagers_mine_document` keeps. It keeps the triager's own page, through the
//! story that fills it: a red is its finding, a run that passes empties it, and the next red is the second.
use temper_engine_kit::{FAILING, FindingState, PASSING, deploy_triaged};

#[test]
fn a_cleared_finding_leaves_the_triagers_mine() {
    let mut d = deploy_triaged();
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    let ids: Vec<u32> = d.findings().iter().map(|finding| finding.id).collect();
    assert_eq!(ids, [1], "the red is the triager's first finding");
    d.push(b"main", "failures", PASSING);
    d.run_until_quiet();
    d.play_tier_runs();
    assert!(d.findings().is_empty(), "the passing run cleared it out of the triager's mine");
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding in mine: {findings:?}") };
    assert_eq!((finding.id, finding.state), (2, FindingState::New), "the next red is the second finding");
}
