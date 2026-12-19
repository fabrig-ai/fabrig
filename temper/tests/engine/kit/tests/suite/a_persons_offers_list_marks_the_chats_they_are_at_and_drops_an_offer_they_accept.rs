//! A person's standing offers list holds the offers of their chats, the oldest kept first, each with its exit, its
//! title and what accepting it does; being at a chat's page marks its offers until the person leaves; only the
//! chat's own person can be at it; and an offer they accept leaves the list.
//!
//! Carries the world's `work/copies/attention.rs` tests `a_copy_chat_is_attended_only_by_its_person_and_without_a_
//! durable_lease` and `an_own_offers_watch_joins_two_chats_and_drops_a_started_offer`. The lease's bounds and the
//! offers' order are `temper-engine-domain-forge`'s, in `copy_attention`; that a lease is kept nowhere is the
//! root's: the story reads the list only, and the restart oracle of every story checks the rest.
use temper_engine_kit::{Act, Ask, CHAT, D, GOAL, Who, deploy};

/// A chat that offers its edit by `way`, then waits for the next offer.
fn offering(d: &mut D, words: &'static str, way: &'static str, file: &'static str) -> u64 {
    let chat = d.work(&CHAT, Ask::words(words).file(file, "An edit"));
    d.next(Who::Charter("chat"), Act::Offer { way, title: "The chat's edit" });
    d.run_until_quiet();
    chat
}

#[test]
fn a_persons_offers_list_marks_the_chats_they_are_at_and_drops_an_offer_they_accept() {
    let mut d = deploy();
    let owner = d.owner();
    let watch = d.watch_offers(owner);
    assert!(d.offers_seen(watch).is_empty(), "a person with no chat has no offer");

    let first = offering(&mut d, "First chat", "land", "first.txt");
    let second = offering(&mut d, "Second chat", "land", "second.txt");
    d.commit_files(first, &[("draft.md", "A checked draft")]);
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Hand over the draft" });
    d.tell(first, "Hand it over");
    d.run_until_quiet();
    let offers = d.offers_seen(watch);
    let shown: Vec<_> = offers.iter().map(|offer| (offer.chat, offer.number, offer.way.as_deref())).collect();
    assert_eq!(shown, [(first, 1, Some("land")), (second, 1, Some("land")), (first, 2, Some("change"))]);
    assert_eq!(offers[2].title, "Hand over the draft");
    assert!(offers[2].prompt.as_deref().is_some_and(|prompt| prompt.starts_with("It lands")), "{offers:?}");
    assert!(offers.iter().all(|offer| !offer.attended), "the person is at no page");

    // Only the chat's own person is at its page; no ordinary task has one.
    let ordinary = d.work(&GOAL, Ask::words("Work that is no chat"));
    let outside = d.sign_in_person("outside");
    assert!(!d.attend(outside, first, false), "another person is not the chat's");
    assert!(!d.attend(owner, ordinary, false), "an ordinary task is no chat");
    assert!(!d.chat_attended(first));
    assert!(d.attend(owner, first, false));
    assert!(d.chat_attended(first), "the chat's own page shows the person at it");
    let attended: Vec<_> = d.offers_seen(watch).iter().map(|offer| offer.attended).collect();
    assert_eq!(attended, [true, false, true], "being at the chat's page marks each of its offers");
    let theirs = d.watch_offers(outside);
    assert!(d.offers_seen(theirs).is_empty(), "the list is the person's own");

    // Leaving ends the attendance, and attending again renews it.
    assert!(d.attend(owner, first, true));
    assert!(!d.chat_attended(first));
    assert!(d.offers_seen(watch).iter().all(|offer| !offer.attended), "leaving ends the attendance");
    assert!(d.attend(owner, first, false));
    assert!(d.attend(owner, first, false));
    assert!(d.attend(owner, first, true));
    assert!(d.offers_seen(watch).iter().all(|offer| !offer.attended), "leaving ends the attendance");

    // Accepting the handover starts its work: the offer is no longer standing.
    d.next(Who::Charter("chat"), Act::Rest); // the change wakes the chat once it has news
    let work = d.accept_offer(first, 2);
    d.run_until_quiet();
    let shown: Vec<_> = d.offers_seen(watch).iter().map(|offer| (offer.chat, offer.number)).collect();
    assert_eq!(shown, [(first, 1), (second, 1)], "the offer that started work {work} left the list");
}
