//! A goal asks the chat of its milestone a question; the chat defers it until another goal lands, and is woken
//! when that goal has.
//!
//! A port of `steering.rs`'s `a_chat_defers_a_goals_question_until_another_goal_lands`. The port drops the
//! question's path through the milestone (its `MessagePass`) and the wording of the deferral: it keeps that the
//! question reaches the chat, that the chat is not woken again while the first goal is at work, and that it is
//! once that goal has landed.
use temper_engine_kit::{Act, Ask, CHAT, Steer, Who, deploy};

#[test]
fn a_chat_defers_a_goals_question_until_another_goal_lands() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: Store\n\n## b: Reads\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [a, b] = d.children(milestone)[..] else { panic!("two goals") };
    d.commit_files(a, &[("store.md", "the layout")]);
    d.next(Who::Task(b), Act::Ask("Can I read the new layout?"));
    d.next(Who::Charter("chat"), Act::Steer(vec![Steer::Defer { until: a, words: "Wait until the layout lands" }]));
    d.next(Who::Charter("chat"), Act::Rest);
    d.run_until("the chat has deferred the question", |d| !d.steered().is_empty());
    assert_eq!(d.steered()[0].refused, None, "the deferral was taken");
    let asleep = d.runs(chat);
    d.run_until("the first goal is done", |d| d.task(a).done);
    assert_eq!(d.runs(chat), asleep, "the chat is not woken while the first goal is at work");
    d.run_until("the chat is woken", |d| d.runs(chat) > asleep);
}
