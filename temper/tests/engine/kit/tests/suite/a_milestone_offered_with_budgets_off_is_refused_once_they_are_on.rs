//! A milestone offered while budgets were off carries goals with no budget. Once budgets are on, accepting it is
//! refused in words naming the goal and telling the chat to deliver it again, and nothing starts: no landing
//! opens, and the offer stands.
//!
//! Carries the world's `land_first::an_unbudgeted_milestone_refuses_before_opening_its_preliminary_landing`. The
//! refusal's words are `temper-engine-domain-translate`'s `a_goal_without_a_budget_line_is_refused_naming_the_first_such_goal_and_its_offer`.
use temper_engine_kit::{Act, Ask, Budgets, CHAT, Who, deploy};

const GOALS: &str = "## reads: Reads\n\n## pages: Pages\nAfter: reads\n";

#[test]
fn a_milestone_offered_with_budgets_off_is_refused_once_they_are_on() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Plan the reads").file("documents/goals.md", GOALS));
    d.next(Who::Charter("chat"), Act::Offer { way: "milestone", title: "The reads" });
    d.run_until_quiet();
    let prompt = d.offer_prompt(chat, 1).expect("the offer states what it does");
    assert!(prompt.starts_with("First this lands"), "its edit lands first: {prompt}");
    d.budgets(Budgets::On);
    let words =
        "offer 1's goal `reads` has no budget: it was offered while budgets were off; the chat delivers it again";
    assert_eq!(d.try_accept_offer(chat, 1), Err(words.into()));
    assert_eq!(d.children(chat), [] as [u64; 0], "nothing started");
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"documents/goals.md"), None, "no landing opened");
    assert_eq!(d.chat_page(chat).offers.len(), 1, "the offer stands");
    assert_eq!(d.try_accept_offer(chat, 1), Err(words.into()), "a second accept is refused alike");
}
