//! A goal of a chat's milestone whose runs keep failing is held, and the hold reaches its person's Needs you, not
//! its chat.
//!
//! A port of `steering.rs`'s `a_goals_exhausted_run_reaches_the_person_past_the_chat`. The port drops the
//! escalation's holder, revision and the inbox row (the page's Needs you shows the hold) and the retry loop's
//! reads of backoff: the goal's runs end failed (`Act::Crash`) until it is held. It keeps that the person is the
//! one asked, and that the chat was never woken for it.
use temper_engine_kit::{Act, Ask, CHAT, NeedKind, Who, deploy};

#[test]
fn a_goals_exhausted_run_reaches_the_person_past_the_chat() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: Store layout\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [goal] = d.children(milestone)[..] else { panic!("one goal") };
    for _ in 0..10 {
        d.next(Who::Task(goal), Act::Crash);
    }
    d.run_until("the goal is held", |d| d.task(goal).hold.is_some());
    let hold = d.task(goal).hold.expect("the goal is held");
    let needs = d.needs();
    let need = needs.iter().find(|need| need.task == goal).unwrap_or_else(|| panic!("no need for the goal: {needs:?}"));
    assert_eq!(need.kind, NeedKind::Escalation);
    assert_eq!(need.words, hold, "the need carries the hold's words");
    assert_eq!(d.runs(chat), 1, "the chat was not woken for it");
}
