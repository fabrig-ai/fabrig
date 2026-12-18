//! A goal's change stalls and holds; the hold's words reach the goal that asked for it, and the change's page.
//! A port of `held_change.rs`'s `a_chat_tells_its_person_why_its_change_holds_before_waiting`, with a goal in
//! the chat's place: the kit's requesters of changes are goals (a chat starts its change by an accepted offer,
//! which the kit does not play), so the original stays for the chat's own notice and reply.
//!
//! The change is held by a stall (its producer ends with its change and pushes nothing) in place of a failed
//! producer, and the port drops the reply and its turn: the scripted wording proves nothing of the product.
use temper_engine_kit::{Act, Ask, Duration, GOAL, Who, deploy};

#[test]
fn a_goal_is_told_why_its_change_holds() {
    let mut d = deploy();
    let goal = d.work(&GOAL, Ask::words("Fix the empty search state").file("search.md", "empty"));
    d.next(Who::Charter("implementer"), Act::NoPush);
    d.run_until_quiet();
    let [change] = d.children(goal)[..] else { panic!("one change: {:?}", d.children(goal)) };
    let stall = d.world().env.limits.forge.change_policy.stall;
    d.pass(stall.saturating_add(Duration::from_secs(60)));
    let hold = d.task(change).hold.expect("the change is held");
    let told = d.told(Who::Charter("goal"));
    assert!(told.contains(&hold), "the goal was told the hold's words: {told:?}");
}
