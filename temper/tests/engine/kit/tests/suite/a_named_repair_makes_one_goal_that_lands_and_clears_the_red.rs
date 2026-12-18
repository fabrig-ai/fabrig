//! The triager names a repair of a red, one goal lands it, and the next run that passes clears the finding.
//! A port of `red_findings.rs`'s `a_dropped_owned_red_holds_until_a_run_passes_then_leaves_mine_and_is_erasable`
//! and of `triager_prover.rs`'s `a_red_meets_the_triager_and_prover_then_clears` and `red_findings.rs`'s
//! `a_goals_passing_repair_clears_its_finding_without_a_return` (deleted from the world: the repair goal's change
//! lands in main, a run passes, and the finding clears with no return to the triager).
//!
//! The port drops the prover, the area handing, the drop and erase of the finding, and the exact words and
//! budget of the goal, which the repair's step tests keep. It keeps the story a person sees: the red is the
//! triager's, its repair is one goal under the triager that lands in main, and once a run passes the finding
//! is no longer its own.
use temper_engine_kit::{Act, FAILING, PASSING, Who, deploy_triaged};

#[test]
fn a_named_repair_makes_one_goal_that_lands_and_clears_the_red() {
    let mut d = deploy_triaged();
    d.next(Who::Charter("triager"), Act::Repair(&["1"]));
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    // The red's run ends first; the repair lands while it is judged, and its own run follows.
    d.play_tier_runs();
    d.play_tier_runs();
    let pulls = d.pulls();
    let [pull] = pulls.as_slice() else { panic!("one pull, the repair goal's: {pulls:?}") };
    assert!(pull.merged.is_some(), "the repair landed");
    assert_eq!(d.file(b"main", b"failures").as_deref(), Some(PASSING.as_bytes()), "the repair is in main");
    let runs = d.tier_runs();
    assert_eq!(runs.last().map(|run| run.passed), Some(Some(true)), "the last run passed: {runs:?}");
    assert!(d.findings().is_empty(), "the passing run cleared the finding out of the triager's mine");
}
