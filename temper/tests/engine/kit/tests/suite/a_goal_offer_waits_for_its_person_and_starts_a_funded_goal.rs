//! A chat's goal offer stands, starting nothing, until its person accepts it; the goal it starts is the chat's
//! delegate, tracked, in the words of the offer and paid from the person's pool.
//!
//! Carries the world's `chat::a_standing_goal_offer_waits_for_the_chats_person` and the engine's half of
//! `a_goal_offer_accepted_in_the_chat_becomes_its_delegate_card`; the Accept button and the accepted line are
//! `temper-client-view`'s `offers_follow_the_conversation_in_newest_first_order` and
//! `a_pending_accept_disables_every_button_then_the_answer_draws_below`, and the delegate's card its
//! `delegation::a_running_change_shows_its_card_after_the_conversation_once_its_call_has_left`.
use temper_engine_kit::{Act, Ask, CHAT, Made, Offer, Who, deploy};

#[test]
fn a_goal_offer_waits_for_its_person_and_starts_a_funded_goal() {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Offer a goal").file("chat.txt", "The offered edit"));
    d.next(Who::Charter("chat"), Act::Offer { way: "goal", title: "A lasting goal" });
    d.run_until_quiet();
    let expected = Offer { number: 1, way: b"goal".as_slice().into(), title: b"A lasting goal".as_slice().into() };
    assert_eq!(d.chat_page(chat).offers, [expected], "the offer stands on the chat's page");
    assert_eq!(d.children(chat), [] as [u64; 0], "a standing offer has started no work beneath the chat");
    assert_eq!(d.needs(), [], "the offer is no card in the inbox");
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat once it has news
    d.hold_landings(true); // the goal waits for the offered edit to land, so it is still live to read
    let goal = d.accept_offer(chat, 1);
    let made = d.made(goal);
    let words = made.words.clone();
    assert!(words.starts_with(b"A lasting goal"), "the goal takes the offer's title: {words:?}");
    assert_eq!(made, Made { words, tracked: Some(1), requester: Some(chat), paid_from_pool: true });
    assert_eq!(d.children(chat), [goal], "the goal is the chat's delegate");
}
