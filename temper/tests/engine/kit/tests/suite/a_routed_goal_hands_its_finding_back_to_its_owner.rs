//! A goal the finding was routed to hands it back, with its reason, and the triager holds it again.
//! A port of `red_findings/returns.rs`'s `a_goal_returns_qa_to_its_owner_with_the_claim_and_a_new_holding`,
//! `return_refuses_missing_unrouted_and_another_tasks_finding` and
//! `returning_a_red_repair_releases_its_cap_without_losing_blame_or_prior_failures`.
//!
//! The port drops the claim a change made before the return, the area that sends a finding to another owner,
//! the holding's generation and the news words. The return's refusals, what it keeps (claim, blame, failures)
//! and the repair cap it releases are the forge step's, in `tests/findings/returning.rs`; the area's owner is
//! `the_owner_chain_uses_standing_then_triager_then_project_owners`. It keeps what the triager's page shows: the
//! finding is new again, the triager's, with the goal's reason.
use temper_engine_kit::{Act, Ask, FindingState, GOAL, Holder, Who, deploy_triaged};

#[test]
fn a_routed_goal_hands_its_finding_back_to_its_owner() {
    let mut d = deploy_triaged();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.file_finding("Checkout fails");
    d.route_finding(1, goal);
    d.next(Who::Charter("goal"), Act::Return { finding: 1, why: "not this goal's" });
    d.run_until_quiet();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!((finding.id, finding.state), (1, FindingState::New), "the finding is new again");
    assert!(matches!(finding.owner, Holder::Task(_)), "the triager holds it: {finding:?}");
    assert_eq!(finding.why.as_deref(), Some(b"not this goal's".as_slice()), "it carries the goal's reason");
}
