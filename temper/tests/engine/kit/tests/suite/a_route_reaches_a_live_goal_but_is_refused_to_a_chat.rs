//! A finding is routed to a live goal, which is told and holds it; a chat is no goal to route it to.
//! A port of `findings.rs`'s `a_route_tells_a_live_goal_but_refuses_a_chat`.
//!
//! The port drops the route's commit with jig's settlement, which the world's
//! `a_route_and_jigs_settlement_are_saved_together` keeps. It keeps what the owner sees: the chat refused in
//! words, the goal told, and the finding routed.
use temper_engine_kit::{Ask, CHAT, FindingState, GOAL, Who, deploy_triaged};

#[test]
fn a_route_reaches_a_live_goal_but_is_refused_to_a_chat() {
    let mut d = deploy_triaged();
    let chat = d.work(&CHAT, Ask::words("Hello"));
    d.run_until_quiet();
    d.file_finding("Checkout fails");
    let refused = d.try_route_finding(1, chat).expect_err("a chat takes no route");
    assert!(refused.contains("goal"), "the refusal says what a route needs: {refused}");
    assert_eq!(d.findings().len(), 1, "the refused finding stays the triager's");
    let goal = d.work(&GOAL, Ask::words("Add a file").file("added.md", "one"));
    d.run_until("the goal's first run", |d| d.runs(goal) == 1);
    d.try_route_finding(1, goal).expect("a live goal takes the route");
    d.run_until_quiet();
    let told = d.told(Who::Task(goal));
    assert!(told.iter().any(|words| words.starts_with(b"Finding 1/1 for you: Checkout fails\n")), "{told:?}");
    let findings = d.findings();
    let [finding] = findings.as_slice() else { panic!("one finding: {findings:?}") };
    assert_eq!(finding.state, FindingState::Routed, "the finding is the goal's to repair");
}
