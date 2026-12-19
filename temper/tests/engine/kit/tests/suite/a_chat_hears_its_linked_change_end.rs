//! A chat offers its copy by the `land` exit and hears one line when the work its person accepted ends: it is woken
//! by the end only if the offer that started the work asked to be, and a later offer's choice replaces an earlier
//! one's. Work that has nothing to land ends in the same line, saying why.
//!
//! A port of `work/copies/ending.rs`'s `a_later_quiet_offer_supersedes_one_that_asked_to_wake`,
//! `a_later_waking_offer_supersedes_one_that_stayed_quiet` and `a_contained_offer_wakes_with_nothing_to_land`. The
//! port drops the news class and the activity rows: it reads the runs the chat had and the words they were handed.
//! The class an offer's wake gives the end is the forge step's, in `copy_branch/tests.rs`'s
//! `a_linked_changes_end_tells_its_chat_in_the_class_its_offers_wake_gives`. The end of work that failed in a
//! finish check, and the end a live run reads without another wake, stay in the world
//! (`work/copies/ending.rs`).
use temper_engine_kit::{Act, Ask, CHAT, D, Who, deploy};

const FIRST: Who = Who::Charter("chat");

/// The chat's runs act in this order, the last parking until the end of its work wakes it.
fn start(acts: impl IntoIterator<Item = Act>) -> (D, u64) {
    let mut d = deploy();
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    for act in acts {
        d.next(FIRST, act);
    }
    d.run_until_quiet();
    (d, chat)
}

/// The lines the chat was told of its work's end.
fn ends(d: &D, chat: u64) -> Vec<String> {
    let told = d.told(Who::Task(chat));
    let lines = told.iter().map(|words| String::from_utf8_lossy(words).into_owned());
    lines.filter(|words| words.starts_with("Your work")).collect()
}

/// The chat, woken by its person's words, offers a second edit.
fn offers_again(d: &mut D, chat: u64) {
    d.commit_files(chat, &[("docs.md", "fixed twice")]);
    d.tell(chat, "Offer it once more");
    d.run_until_quiet();
}

#[test]
fn a_chat_hears_its_linked_change_end() {
    // A later quiet offer stands in for one that asked to wake: the landing wakes nothing and waits for the next wake.
    let offer = Act::Offer { way: "land", title: "Fix the typo" };
    let quiet = Act::OfferQuiet { way: "land", title: "Fix the typo" };
    let (mut d, chat) = start([offer.clone(), quiet.clone(), Act::Rest]);
    offers_again(&mut d, chat);
    assert_eq!(d.runs(chat), 2);
    let change = d.accept_offer(chat, 2);
    d.run_until_quiet();
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed twice".as_slice()), "the work landed");
    assert_eq!(d.runs(chat), 2, "a quiet offer is not woken by its landing");
    assert!(ends(&d, chat).is_empty(), "no run has heard of it yet");
    d.tell(chat, "Anything new?");
    d.run_until_quiet();
    let heard = ends(&d, chat);
    let prefix = format!("Your work landed: task {change}, `Fix the typo`, into main at ");
    let [line] = heard.as_slice() else { panic!("one line of the landing: {heard:#?}") };
    assert!(line.starts_with(&prefix) && line.ends_with(" (offer 2)."), "{line}");
    assert_eq!(d.runs(chat), 3, "only the person's words woke the chat");

    // A later waking offer stands in for one that stayed quiet: the landing wakes the chat once.
    let (mut d, chat) = start([quiet, offer.clone(), Act::Rest]);
    offers_again(&mut d, chat);
    assert_eq!(d.runs(chat), 2);
    let change = d.accept_offer(chat, 2);
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 3, "the landing woke the chat once");
    let heard = ends(&d, chat);
    let prefix = format!("Your work landed: task {change}, `Fix the typo`, into main at ");
    let [line] = heard.as_slice() else { panic!("one line of the landing: {heard:#?}") };
    assert!(line.starts_with(&prefix) && line.ends_with(" (offer 2)."), "{line}");

    // Work its base already holds has nothing to land: the chat is woken and told so.
    let (mut d, chat) = start([offer, Act::Rest]);
    let change = d.accept_offer(chat, 1);
    d.main_takes(&format!("temper/{chat}/o{chat}"));
    d.run_until_quiet();
    assert_eq!(d.runs(chat), 2, "the end woke the chat once");
    let heard = ends(&d, chat);
    let said = format!(
        "Your work won't land: task {change}, `Fix the typo`, ended with nothing to land: The landing branch already contains its head "
    );
    let [line] = heard.as_slice() else { panic!("one line of the end: {heard:#?}") };
    assert!(line.starts_with(&said) && line.ends_with(". (offer 1)."), "{line}");
}
