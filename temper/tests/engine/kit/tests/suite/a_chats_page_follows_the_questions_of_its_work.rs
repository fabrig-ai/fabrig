//! A chat's page shows the work its accepted offer started and what that work asks: a question the chat judges
//! itself is counted answered and never waits; one it passes to its person as a card waits, with its card, and the
//! work asks them until they answer it.
//!
//! A port of `work/copies/watch.rs`'s `a_copy_watch_follows_its_chats_decision_and_its_cards_lifetime`. The port
//! drops the watch and the rows it joins: it reads the chat's page after each step. What marks the copy again when
//! such a fact moves, and the page's rows for the work's other states, are the root's, in
//! `route/forge_route/tests/copy_marks.rs` and `tests/kinds/copy/started.rs`.
use temper_engine_kit::{Act, Ask, CHAT, D, NeedKind, Who, deploy};

const WAYS: &[u8] =
    b"offer = ['change']\n[defaults]\nquestions = 'up'\n[defaults.reaches]\nimplementation = 'decide'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";

/// A chat whose accepted change asks the question the chat judges, as the chat's person's table says: `decide` of
/// its own, or by a card to its person.
fn asked(decided_by_chat: bool) -> (D, u64, u64) {
    let mut d = deploy();
    if decided_by_chat {
        d.add_way(&[
            (b".temper/ways.toml", WAYS),
            (b".temper/ways/change.toml", CHANGE),
            (b".temper/charters/chat.md", CHAT_WORDS),
            (b".temper/charters/implementer.md", BUILD),
        ]);
    }
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.run_until_quiet();
    d.next(Who::Charter("implementer"), Act::Ask("Which behaviour should we keep?"));
    let decide = Act::Decide { kind: "implementation", question: "Which behaviour?", options: &["Small", "Broad"] };
    d.next(Who::Charter("chat"), decide);
    d.next(Who::Charter("chat"), Act::Rest); // the work's end wakes the chat
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    (d, chat, change)
}

#[test]
fn a_chats_page_follows_the_questions_of_its_work() {
    // The chat judges the question itself: the page counts it answered, and nothing waits.
    let (mut d, chat, change) = asked(true);
    let started = d.chat_page(chat).started;
    let [work] = started.as_slice() else { panic!("one started work") };
    assert_eq!((work.task, work.answered, work.waiting.len()), (change, 1, 0), "{work:?}");
    assert_eq!(work.state.as_ref(), b"landed");

    // The chat passes it to its person as a card: the page shows the question with its card, and the work asks.
    let (mut d, chat, change) = asked(false);
    let needs = d.needs();
    let [card] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(card.kind, NeedKind::Card, "the chat asks its person by a card");
    let started = d.chat_page(chat).started;
    let [work] = started.as_slice() else { panic!("one started work") };
    assert_eq!((work.task, work.answered), (change, 0));
    assert_eq!(work.state.as_ref(), b"asks you");
    let [(_, Some(carded))] = work.waiting[..] else { panic!("one question waits with a card: {work:?}") };
    assert_eq!(carded, card.task, "the question waits with its card");
    assert!(String::from_utf8_lossy(&card.words).contains("Which behaviour should we keep?"), "the card asks it");

    // The person answers the card: the question no longer waits and the work goes on.
    d.answer(card, "Use it");
    d.run_until_quiet();
    let started = d.chat_page(chat).started;
    let [work] = started.as_slice() else { panic!("one started work") };
    assert!(work.waiting.is_empty(), "{work:?}");
    assert_ne!(work.state.as_ref(), b"asks you");
}
