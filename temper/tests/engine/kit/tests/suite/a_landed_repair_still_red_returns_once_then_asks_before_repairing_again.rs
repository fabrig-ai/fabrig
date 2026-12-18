//! A repair that lands and leaves a test failing returns its finding to the triager for one retry; the retry
//! failing too, the triager is told to ask before repairing it again.
//! A port of `red_findings/repairs.rs`'s `a_landed_repair_still_red_returns_for_one_retry_then_asks_before_repairing_again`.
//!
//! The port drops the finding's rows (its claim, attempts, deadline and `Back:` news), the repair's words and the
//! retry that never lands, which the step tests of `temper-engine-domain-forge` keep. It keeps the story: two
//! repairs land in main and the red still fails, and the third is refused in the words the triager reads.
use temper_engine_kit::{Act, FAILING, FindingState, Holder, Who, deploy_triaged};

#[test]
fn a_landed_repair_still_red_returns_once_then_asks_before_repairing_again() {
    let mut d = deploy_triaged();
    d.next(Who::Charter("triager"), Act::TryRepair(&["1"]));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("failures", "suite.alpha\n")]));
    d.push(b"main", "failures", FAILING);
    d.run_until_quiet();
    d.play_tier_runs();
    d.play_tier_runs();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!(finding.state, FindingState::New, "the first repair left a test failing: it returns");
    let Holder::Task(triager) = finding.owner else { panic!("the triager holds it: {finding:?}") };
    // The triager may repair it once more; the retry lands and the red still fails.
    d.next(Who::Charter("triager"), Act::TryRepair(&["1"]));
    d.next(Who::Charter("implementer"), Act::Deliver(vec![("failures", "suite.alpha\nsuite.alpha\n")]));
    d.tell(triager, "Repair finding 1 again.");
    d.run_until_quiet();
    d.play_tier_runs();
    d.play_tier_runs();
    assert_eq!(d.pulls().len(), 2, "both repairs landed");
    // The third is refused, and the finding stays the triager's.
    d.next(Who::Charter("triager"), Act::TryRepair(&["1"]));
    d.tell(triager, "Repair finding 1 once more.");
    d.run_until_quiet();
    let named = d.repairs_named();
    assert!(
        matches!(named, [Ok(first), Ok(second), Err(_)] if first != second),
        "two goals, then a refusal: {named:?}"
    );
    assert_eq!(named[2], Err("ask before repairing finding 1/1 again".to_owned()));
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!((finding.id, finding.state), (1, FindingState::New));
}
