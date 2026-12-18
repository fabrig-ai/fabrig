//! A chat lists the goals of its milestone, and sends words to one of them, as itself.
//!
//! A port of `steering.rs`'s `a_chats_plan_lists_its_milestone_and_live_goals` and
//! `a_chat_sends_words_as_itself_to_a_milestone_goal`. The port drops the plan's exact lines (spec revisions and
//! the gathering's description) and the goal's activity row: it keeps that the chat's brief names the milestone
//! and each goal below it, and that the words reach the running goal.
use temper_engine_kit::{Act, Ask, CHAT, Steer, Who, deploy};

const WORDS: &str = "Keep the old layout readable";

#[test]
fn a_chat_sends_words_to_its_milestones_goal() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", "## a: A\n\n## b: B\n"));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let milestone = d.accept_offer(chat, 1);
    let [a, b] = d.children(milestone)[..] else { panic!("two goals") };
    for goal in [a, b] {
        d.next(Who::Task(goal), Act::Wait);
    }
    d.run_until_quiet();
    d.next(Who::Charter("chat"), Act::Steer(vec![Steer::Tell { task: a, words: WORDS }]));
    d.tell(chat, "Go on");
    d.run_until_quiet();
    let brief: Vec<String> =
        d.told(Who::Task(chat)).iter().map(|text| String::from_utf8_lossy(text).into_owned()).collect();
    for goal in [a, b] {
        let line = format!("delegate {goal} of {milestone}: ");
        assert!(brief.iter().any(|text| text.contains(&line)), "the chat's brief lists goal {goal}");
    }
    assert!(d.told(Who::Task(a)).iter().any(|words| words.as_ref() == WORDS.as_bytes()), "the goal heard the words");
    assert!(!d.told(Who::Task(b)).iter().any(|words| words.as_ref() == WORDS.as_bytes()), "the other did not");
    assert!(d.steered().iter().all(|call| call.chat == chat && call.refused.is_none()));
}
