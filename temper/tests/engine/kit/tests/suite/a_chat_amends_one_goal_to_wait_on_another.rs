//! A chat amends one goal of its milestone to wait on another, and the goal has no run until the other ends.
//!
//! A port of `steering.rs`'s `a_chat_amends_one_goal_to_wait_on_another`. The port drops the amendment's row in
//! the goal's history and its reading of the spec revision from the chat's plan: it keeps the order the
//! amendment makes, seen as the goal's runs.
use temper_engine_kit::{Act, Ask, CHAT, Steer, Who, deploy};

#[test]
fn a_chat_amends_one_goal_to_wait_on_another() {
    let mut d = deploy();
    let goals = "## a: Store layout\n\n## b: Readers\n\n## c: Pages\nAfter: a\n";
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", goals));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [a, b, c] = d.children(milestone)[..] else { panic!("three goals") };
    d.commit_files(a, &[("a.md", "layout")]);
    d.next(Who::Task(b), Act::Wait);
    d.next(Who::Charter("chat"), Act::Steer(vec![Steer::After { goal: c, after: b }]));
    d.tell(chat, "Go on"); // the chat steers while the first goal is still at work
    d.run_until_quiet();
    assert!(d.task(a).done, "the goal it waited on ended");
    assert_eq!(d.runs(c), 0, "the amended goal waits on the one still running");
    assert_eq!(d.steered().iter().filter(|call| call.refused.is_none()).count(), 1);
}
