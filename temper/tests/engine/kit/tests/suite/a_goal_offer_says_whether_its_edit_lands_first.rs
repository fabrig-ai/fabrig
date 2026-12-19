//! A chat's goal offer says on its page whether its edit lands first. An offer with no edit starts its goal at once
//! and opens no landing; an offer with an edit lands it, then the goal starts at main.
//!
//! Carries the world's `land_first::a_stock_goal_at_the_copy_base_starts_without_landing` and
//! `a_goal_offer_at_the_copy_base_has_no_preliminary_landing`. What the accept opens in each case is
//! `temper-engine-domain-ways`' `work::accept::tests::an_offer_opens_nothing_first_unless_it_pins_a_landing_and_then_the_next_accept_waits_on_it`;
//! the offer's prompts are its `milestone_prompts_keep_landing_waits_and_only_show_spend_while_on`.
use jig_domain_core::documents::PhaseLine;
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

#[test]
fn a_goal_offer_says_whether_its_edit_lands_first() {
    let mut d = deploy();
    let bare = d.work(&CHAT, Ask::words("Start a goal at once"));
    d.next(Who::Charter("chat"), Act::OfferUnchanged { way: "goal", title: "A goal at the base" });
    d.run_until_quiet();
    let prompt = d.offer_prompt(bare, 1).expect("the offer states what it does");
    assert_eq!(prompt, "It lands after CI, once up to date.", "nothing lands first");
    d.next(Who::Charter("chat"), Act::Rest); // the goal's end wakes the chat
    let goal = d.accept_offer(bare, 1);
    assert_eq!(d.children(bare), [goal], "only the goal was opened");
    let phase = d.task(goal).phase;
    assert!(!matches!(phase, PhaseLine::Waiting { .. }), "the goal waits for no landing: {phase:?}");
    d.run_until_quiet();
    assert!(d.task(goal).done, "the goal ran and ended done: {:?}", d.task(goal).result);

    let edited = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("chat.txt", "Checked edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "A goal after its edit" });
    d.run_until_quiet();
    let prompt = d.offer_prompt(edited, 1).expect("the offer states what it does");
    assert!(
        prompt.starts_with("First this lands after CI, once up to date; then the work starts. It lands after CI"),
        "the edit lands first: {prompt}"
    );
    assert!(prompt.ends_with("The chat wakes when what lands first lands, or when it won't."), "{prompt}");
    assert_eq!(d.file(b"main", b"chat.txt"), None, "the offer lands nothing by itself");
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat once it has news
    d.next(Who::Charter("chat"), Act::Rest); // and again once the goal has landed
    let goal = d.accept_offer(edited, 1);
    let phase = d.task(goal).phase;
    let PhaseLine::Waiting { dependencies, .. } = phase else { panic!("the goal waits for its landing: {phase:?}") };
    let [landing] = dependencies.as_slice() else { panic!("the goal waits for the landing alone: {dependencies:?}") };
    assert_ne!(*landing, goal);
    d.run_until_quiet();
    assert!(d.task(*landing).done, "the landing ended done: {:?}", d.task(*landing).result);
    assert_eq!(d.children(edited), [goal], "the landing is no delegate of the chat");
    assert_eq!(d.file(b"main", b"chat.txt").as_deref(), Some(b"Checked edit".as_slice()));
    assert!(d.task(goal).done, "the goal ended done: {:?}", d.task(goal).result);
}
