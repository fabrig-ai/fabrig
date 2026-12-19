//! A goal held on the findings routed to it that neither claims nor returns goes on to land once it has handed the
//! last of them back, and not before: each goes back to the triager with the goal's reason.
//! A port of `goal_acceptance.rs`'s `returning_the_last_finding_releases_without_moving_the_branch` and
//! `only_the_last_departure_releases_a_closer_held_on_two_findings`.
//!
//! The port drops the closer's acceptance rows, the decision that commits the return and the release together
//! and the branch and main left where they were: the rows' rules are the closer's, in `policy::tests`, the
//! forge step's, in `tests::acceptance`, and the route's, in `closer_route::tests::recheck`; the decision's atomic
//! commit is the world's, which keeps it. It keeps what the person sees: the hold names both findings and stands
//! after the first goes back, the goal lands in main once the second has, and both findings are the triager's.
use temper_engine_kit::{Act, Ask, FindingCall, FindingState, GOAL, Holder, Tool, Who, deploy_triaged};

#[test]
fn a_goal_that_returns_its_routed_findings_goes_on_to_land() {
    let mut d = deploy_triaged();
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.file_finding("Checkout fails");
    d.route_finding(1, goal);
    d.file_finding("Cart fails");
    d.route_finding(2, goal);
    d.run_until_quiet();
    let closer = *d.children(goal).last().expect("the goal's closer");
    let held = d.task(closer).hold.expect("the closer is held on both findings");
    assert!(String::from_utf8_lossy(&held).contains("neither claimed nor returned: finding 1/1, finding 1/2"));
    assert_eq!(d.file(b"main", b"added.md"), None, "the goal has not landed");

    d.next(
        Who::Charter("goal"),
        Act::Call(vec![Tool::Finding(FindingCall::Return { number: 1, why: b"not this goal's".as_slice().into() })]),
    );
    d.tell(goal, "Hand the first finding back.");
    d.run_until_quiet();
    assert_eq!(d.task(closer).hold.as_deref(), Some(&*held), "the second finding still holds it");
    assert_eq!(d.file(b"main", b"added.md"), None, "the goal has not landed");

    d.next(
        Who::Charter("goal"),
        Act::Call(vec![Tool::Finding(FindingCall::Return { number: 2, why: b"nor this one".as_slice().into() })]),
    );
    d.tell(goal, "Hand the second finding back.");
    d.run_until_quiet();
    assert_eq!(d.task(closer).hold, None, "the last finding going back released it");
    assert_eq!(d.file(b"main", b"added.md").as_deref(), Some(b"one".as_slice()), "the goal landed");
    let mut findings = d.findings();
    findings.sort_by_key(|finding| finding.id);
    let [first, second] = findings.as_slice() else { panic!("two findings: {findings:?}") };
    for (finding, why) in [(first, "not this goal's"), (second, "nor this one")] {
        assert_eq!(finding.state, FindingState::New, "{finding:?}");
        assert!(matches!(finding.owner, Holder::Task(_)), "the triager holds it: {finding:?}");
        assert_eq!(finding.why.as_deref(), Some(why.as_bytes()), "{finding:?}");
    }
}
