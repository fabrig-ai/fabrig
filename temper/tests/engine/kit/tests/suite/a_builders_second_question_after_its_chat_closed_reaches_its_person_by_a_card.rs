//! A chat hands its work over by `change`, and the person closes the chat with the builder's first question
//! unanswered: it reaches them in Needs you under the change, and their answer wakes the builder. The builder's
//! next question has no chat to go up to: it reaches the person as a card naming the change and the question. The
//! person cancels the card, and the builder is told its person gave no answer; the change lands.
//!
//! A port of `work/copies/delegate.rs`'s `a_question_queued_before_close_asks_its_person_when_its_turn_comes` and
//! `a_closed_chats_handover_answers_no_answer_when_its_person_task_is_cancelled`. The port drops the change's
//! rows of open questions (the first asked and the second taken) and the card's link to its question: it reads
//! Needs you, the card's words and the answer the builder heard.
use temper_engine_kit::{Act, Ask, CHAT, Duration, NeedKind, Op, Who, deploy};

const WAYS: &[u8] = b"offer = ['change']\n[defaults]\nquestions = 'up'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";

#[test]
fn a_builders_second_question_after_its_chat_closed_reaches_its_person_by_a_card() {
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
    d.next(Who::Charter("implementer"), Act::Ask("Which behaviour should we keep?"));
    d.next(Who::Charter("implementer"), Act::Ask("What should the test cover?"));
    d.next(Who::Charter("chat"), Act::Rest);
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    let needs = d.needs();
    let [first] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!((first.kind, first.task), (NeedKind::Question, change));
    assert_eq!(String::from_utf8_lossy(&first.words), "Which behaviour should we keep?");

    d.answer(first, "Keep the new behaviour");
    d.run_until_quiet();
    let [one, two] = d.asked() else { panic!("two questions asked: {:?}", d.asked()) };
    let (one, two) = (*one, *two);
    assert_eq!(d.question(one.to, one.question).answer.as_deref(), Some(b"Keep the new behaviour".as_slice()));
    let needs = d.needs();
    let [card] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!(card.kind, NeedKind::Card, "no chat is left to take the question");
    assert_eq!(
        String::from_utf8_lossy(&card.words),
        format!("Change {change} asks (question {}): What should the test cover?", two.question)
    );
    assert!(!d.task(change).done, "the change waits for its person");

    let owner = d.owner();
    let cancel = Op::Cancel { task: card.task, reason: b"No answer".as_slice().into(), grace: None };
    d.try_act_as(owner, Some(1), cancel).expect("the person cancels the card");
    d.run_until_quiet();
    let told = d.question(two.to, two.question).answer;
    assert_eq!(told.as_deref(), Some(b"The change's person gave no answer.".as_slice()));
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
