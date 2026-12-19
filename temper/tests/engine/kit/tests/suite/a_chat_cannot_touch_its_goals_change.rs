//! A chat steers the goals of its milestone, and not the change a goal made: its words and its cancel are refused.
//!
//! A port of `steering.rs`'s `a_chat_cannot_message_or_cancel_its_goals_change`. The port drops the wording of
//! the refusals and the fixture's cleanup: it keeps that both calls were refused, that the change did not hear
//! the words, and that it was not cancelled.
use temper_engine_kit::{Act, Ask, CHAT, Steer, Who, deploy};

#[test]
fn a_chat_cannot_touch_its_goals_change() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: Store layout\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [goal] = d.children(milestone)[..] else { panic!("one goal") };
    d.commit_files(goal, &[("a.md", "layout")]);
    d.next(Who::Charter("implementer"), Act::Wait); // the change stays live
    d.run_until("the goal made its change", |d| !d.children(goal).is_empty());
    let change = d.children(goal)[0];
    let calls = vec![Steer::Tell { task: change, words: "Hurry" }, Steer::Cancel { task: change }];
    d.next(Who::Charter("chat"), Act::Steer(calls.clone()));
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let steered: Vec<_> = d.steered().iter().map(|call| (call.steer.clone(), call.refused.is_some())).collect();
    assert_eq!(steered, [(calls[0].clone(), true), (calls[1].clone(), true)], "both calls were refused");
    assert!(!d.told(Who::Task(change)).iter().any(|words| words.as_ref() == b"Hurry"));
    assert!(d.task(change).result.is_none(), "the change was not cancelled");
}
