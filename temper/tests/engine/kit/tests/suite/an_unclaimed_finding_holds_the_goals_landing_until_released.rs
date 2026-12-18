//! A finding routed to a goal that neither claims nor returns it holds the goal's landing, saying so; the
//! person's release lets the goal land, and the finding goes back to the triager.
//! A port of `goal_acceptance.rs`'s `an_unclaimed_finding_holds_after_close_before_landing` and of
//! `finding_deferrals.rs`'s `a_goal_lands_after_a_person_releases_its_routed_finding_check`.
//!
//! The port drops the closer's acceptance rows, the head the check pins and the merge count, which the world's
//! `goal_acceptance` tests keep (with the skipped close, the measurement's rechecks, the late routes and the
//! releases a return or a clearing run makes). It keeps the story: the goal's file is not in main while the
//! finding stands; once the person releases the hold the goal lands, and the finding goes back to the triager.
use temper_engine_kit::{Ask, FindingState, GOAL, Holder, deploy_triaged};

#[test]
fn an_unclaimed_finding_holds_the_goals_landing_until_released() {
    let mut d = deploy_triaged();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    // The goal has made its change when the finding is routed to it.
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.file_finding("Checkout fails");
    d.route_finding(1, goal);
    d.run_until_quiet();
    let closer = *d.children(goal).last().expect("the goal's closer");
    let hold = d.task(closer).hold.expect("the closer is held");
    let words = String::from_utf8_lossy(&hold);
    assert!(words.contains("neither claimed nor returned: finding 1/1"), "{words}");
    assert_eq!(d.file(b"main", b"added.md"), None, "the goal has not landed");

    d.release(closer);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the goal landed");
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!(finding.state, FindingState::New, "the finding went back");
    assert!(matches!(finding.owner, Holder::Task(_)), "to the triager: {finding:?}");
    let said = format!("goal {goal} landed without it");
    assert_eq!(finding.why.as_deref(), Some(said.as_bytes()));
}
