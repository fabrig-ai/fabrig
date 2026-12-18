//! A chat amends its goal at the spec revision it read, and a second amend naming that same revision is answered
//! moved, naming the revision the goal holds now; the goal keeps the first amendment.
//!
//! A port of `escalation.rs`'s `an_amend_naming_an_old_spec_revision_is_answered_moved`, with a chat and its
//! milestone's goal for the delegate: the port drops the unchanged record the original compared.
use temper_engine_kit::{Act, Ask, CHAT, CallAnswer, Who, deploy, moved_spec};

#[test]
fn an_amend_naming_an_old_revision_is_answered_moved() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: Store layout\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [goal] = d.children(milestone)[..] else { panic!("one goal") };
    d.next(Who::Task(goal), Act::Wait);
    d.run_until_quiet();
    let first = d.spec_revision(goal);
    let calls = vec![d.amending(goal, first, "Lay the store out by date"), d.amending(goal, first, "An old view")];
    d.next(Who::Charter("chat"), Act::Call(calls));
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let answers: Vec<_> = d.called().iter().filter(|called| called.task == chat).map(|called| &called.answer).collect();
    let [CallAnswer::Amended { revision, .. }, stale] = answers[..] else { panic!("two answers: {answers:?}") };
    assert_eq!(moved_spec(stale), Some(*revision), "the stale amend is told the revision the goal holds");
    assert_eq!(d.spec_revision(goal), *revision, "the stale amend changed nothing");
}
