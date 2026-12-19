//! A milestone offer whose goal its person may not afford is refused in words, the milestone it began is
//! cancelled, and the offer stands to be accepted again.
//!
//! A port of `work/copies/milestone.rs`'s `a_refused_milestone_goal_cancels_the_tree_and_leaves_the_offer_standing`.
//! The port drops the commit-by-commit cut of the accept and the second refusal answering the same words: it
//! keeps the refusal's words, the cancelled tree as the pages show it, and the retry that starts the goals once
//! the person may spend again.
use temper_engine_kit::{Act, Ask, Budgets, CHAT, Who, deploy};

const GOALS: &str = "## store: Store layout\nBudget: 10\n\n## reads: Readers\nBudget: 20\n";

#[test]
fn a_refused_milestone_goal_cancels_the_tree_and_the_offer_stands() {
    let mut d = deploy();
    d.budgets(Budgets::On);
    let chat = d.work(&CHAT, Ask::words("Plan the store").file("documents/goals.md", GOALS));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The store" });
    d.run_until_quiet();
    let spend = d.limit_owner_spend(1_900);
    let why = d.try_accept_offer(chat, 1).expect_err("the second goal costs more than the person may spend");
    assert!(why.starts_with("offer 1's goal `reads` was refused: "), "{why}");
    let [milestone] = d.children(chat)[..] else { panic!("the refused accept left one milestone") };
    let goals = d.children(milestone);
    for task in [milestone, goals[0]] {
        let view = d.task(task);
        assert!(!view.done && view.result.as_deref() == Some(why.as_bytes()), "task {task} was cancelled in the words");
    }
    assert_eq!(d.chat_page(chat).offers.len(), 1, "the offer stands");
    assert_eq!(d.try_accept_offer(chat, 1), Err(why), "the same accept is refused the same way");
    d.limit_owner_spend(spend);
    let retry = d.try_accept_offer(chat, 1).expect("the offer starts once the person may spend");
    assert_ne!(retry, milestone);
    assert_eq!(d.children(retry).len(), 2, "the retry made both goals");
}
