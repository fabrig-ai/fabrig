//! A red the triager sent to a repair goal comes back to it when the goal ends and a run still fails.
//! A port of `red_findings.rs`'s `a_claimed_red_that_still_fails_goes_back_to_its_owner` (deleted from the world) and
//! `a_landed_goal_returns_its_red_after_the_next_judgment`.
//!
//! The port drops the claim a change makes by naming the finding, the words of the finding's `Back:` line and
//! the news the triager is sent, which the world's tests keep. It keeps the story a person sees: the repair
//! lands, a later run still fails, and the finding is new again in the triager's mine.
use temper_engine_kit::{Act, FAILING, FindingState, Holder, Who, deploy_triaged};

#[test]
fn a_repaired_red_that_still_fails_goes_back_to_its_triager() {
    let mut d = deploy_triaged();
    d.next(Who::Charter("triager"), Act::Repair(&["1"]));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("failures", "suite.alpha\n")]));
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    d.play_tier_runs();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!((finding.id, finding.state), (1, FindingState::New), "the same red is new again");
    assert!(matches!(finding.owner, Holder::Task(_)), "the triager holds it: {finding:?}");
    let runs = d.tier_runs();
    assert_eq!(runs.last().map(|run| run.passed), Some(Some(false)), "the repair's run failed: {runs:?}");
}
