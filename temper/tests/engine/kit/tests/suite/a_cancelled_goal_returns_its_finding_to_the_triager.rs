//! A goal the finding was routed to ends cancelled; the finding goes back to the triager, saying why.
//! A port of `finding_deferrals.rs`'s `a_failed_goal_returns_its_finding_to_the_triager` and
//! `an_unclaimed_finding_goes_back_when_its_goal_finishes`.
//!
//! The port drops the holding's generation, the jig holding and the news line, which the world keeps. It tells
//! the ending by a cancel, since a goal's failed run leaves the goal idle in the kit; the words for each ending
//! (`task N failed`, `routed after goal N's landing`) are the forge step's, in `judging.rs`'s
//! `a_routed_finding_that_is_no_red_returns_at_once_saying_how_its_goal_ended`. It keeps the page: the
//! finding is new in the triager's mine, with the reason.
use temper_engine_kit::{Act, Ask, FindingState, GOAL, Holder, Who, deploy_triaged};

#[test]
fn a_cancelled_goal_returns_its_finding_to_the_triager() {
    let mut d = deploy_triaged();
    d.next(Who::Charter("implementer"), Act::Wait); // The goal's change is under way when it is cancelled.
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.file_finding("Checkout fails");
    d.route_finding(1, goal);
    d.run_until_quiet();
    d.cancel(goal);
    d.run_until_quiet();
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!(finding.state, FindingState::New);
    assert!(matches!(finding.owner, Holder::Task(_)), "the triager holds it: {finding:?}");
    let said = format!("task {goal} was cancelled");
    assert_eq!(finding.why.as_deref(), Some(said.as_bytes()), "the finding says why it came back");
    assert_eq!(d.file(b"main", b"added.md"), None, "the cancelled goal landed nothing");
}
