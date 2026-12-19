//! A builder of a chat's change asks whether it may add a dependency. The table asks, so the chat puts the question
//! to its person as a card; its page says the work asks, and the card names the builder, the change and the chat.
//! The person's answer wakes the chat, which answers the builder, and the change lands.
//!
//! A port of `work/copies/delegate/judgement.rs`'s `on_as_set_the_chat_asks_by_a_card_and_answers_its_builder`
//! and of the path and card of `a_card_need_carries_the_askers_path_and_the_chats_reach` (the point read of
//! that need stays in the world), with a copy chat in place of the goal of the story beside it. The port drops the
//! chat's decided rows and the card's record, which the forge's and the translator's unit tests hold, and the
//! text of the call's answer, which `temper-engine-smith` tests.
use temper_engine_kit::{Act, Ask, CHAT, NeedKind, Who, deploy};

const WAYS: &[u8] = b"offer = ['change']\n[defaults]\nquestions = 'up'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";
const ANSWER: &str = "Add it and keep the lockfile in this patch";

#[test]
fn a_copy_chat_asks_its_person_by_a_card_and_their_answer_reaches_the_builder() {
    let mut d = deploy();
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/change.toml", CHANGE),
        (b".temper/charters/chat.md", CHAT_WORDS),
        (b".temper/charters/implementer.md", BUILD),
    ]);
    let chat = d.work(&CHAT, Ask::words("Fix a typo in the docs").file("docs.md", "fixed"));
    d.next(Who::Charter("chat"), Act::Offer { way: "change", title: "Fix the typo" });
    d.run_until_quiet();
    d.next(Who::Charter("implementer"), Act::Ask("Can I add crc32fast?\n\nOur patch needs a checksum."));
    d.next(
        Who::Charter("chat"),
        Act::Decide {
            kind: "dependency",
            question: "Add crc32fast as a dependency?",
            options: &["Add crc32fast", "Write our own"],
        },
    );
    d.next(Who::Charter("chat"), Act::Answer(ANSWER));
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert_eq!(d.asked().len(), 1, "one question asked: {:?}", d.asked());
    let asked = d.asked()[0];
    assert_eq!(d.question(asked.to, asked.question).answer, None, "the builder waits for the person");
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(need.kind, NeedKind::Card);
    let words = String::from_utf8_lossy(&need.words);
    let card = need.task;
    assert_eq!(
        words,
        "Add crc32fast as a dependency?\n\nThe choice is the person's.\n\nYour work asks: Can I add crc32fast?\n\nChoice: Add crc32fast (recommended)\nChoice: Write our own"
    );
    let part = d.need_card(need).expect("a card of the chat's");
    let builder = asked.asker;
    assert_eq!(part.asker, change, "the card is for the question the change holds");
    assert_eq!(part.path, [(builder, "build"), (change, "change"), (chat, "chat")], "from the asker up to the chat");
    let started = d.chat_page(chat).started;
    let [work] = started.as_slice() else { panic!("one accepted offer: {started:?}") };
    assert_eq!(work.state.as_ref(), b"asks you");
    assert_eq!(work.waiting, [(part.question, Some(card))]);
    d.answer(need, "Yes, add it");
    d.run_until_quiet();
    let answer = d.question(asked.to, asked.question).answer.expect("the builder's question was answered");
    assert_eq!(String::from_utf8_lossy(&answer), ANSWER, "the chat's answer reaches the builder, not the person's");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
    assert!(d.chat_page(chat).started[0].waiting.is_empty(), "the question has left the chat's page");
}
