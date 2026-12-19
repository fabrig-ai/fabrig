//! A chat hands its work over by `change`, and the builder asks a question the chat leaves unanswered. While the
//! chat is open the question is the chat's, and Needs you holds nothing. The person closes the chat: the work moves
//! to them and the question reaches Needs you under the change, where their answer wakes the builder, whose change
//! lands in main. The chat's end is no end of its work.
//!
//! A port of `work/copies/delegate.rs`'s `task_cancel_keeps_the_handover_and_its_question_until_it_lands`. The port
//! drops the work's requester and funder rows, the chat's copy refs and its second ctl refusal (a close of a chat
//! already closed is `a_close_of_a_chat_already_closed_is_refused`): it reads Needs you before and after the close,
//! the answer the builder heard, and the file in main.
use temper_engine_kit::{Act, Ask, CHAT, Duration, NeedKind, Who, deploy};

const WAYS: &[u8] = b"offer = ['change']\n[defaults]\nquestions = 'up'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";

#[test]
fn a_closed_chats_handover_asks_its_person_and_lands_on_the_answer() {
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
    d.next(Who::Charter("chat"), Act::Rest); // the chat hears the question and leaves it
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let asked = *asked;
    assert_eq!(d.question(asked.to, asked.question).answer, None, "the question waits");
    assert_eq!(d.needs(), [], "the open chat holds it: the person is asked nothing");
    assert!(!d.task(change).done);

    d.close_chat(chat, Duration::ZERO);
    d.run_until_quiet();
    let needs = d.needs();
    let [need] = needs.as_slice() else { panic!("one need: {needs:?}") };
    assert_eq!((need.kind, need.task), (NeedKind::Question, change), "the closed chat's question is the change's");
    assert_eq!(String::from_utf8_lossy(&need.words), "Which behaviour should we keep?");
    assert!(!d.task(change).done, "the change goes on without its chat");
    assert_eq!(d.file(b"main", b"docs.md"), None, "nothing landed before the answer");

    d.answer(need, "Keep the new behaviour");
    d.run_until_quiet();
    let answer = d.question(asked.to, asked.question).answer;
    assert_eq!(answer.as_deref(), Some(b"Keep the new behaviour".as_slice()), "the builder heard the person");
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()));
    assert_eq!(d.needs(), [], "nothing waits for the person");
}
