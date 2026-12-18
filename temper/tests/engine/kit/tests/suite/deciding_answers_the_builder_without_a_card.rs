//! A copy chat judges its builder's question where its project's table decides: the chat's judgement answers the
//! builder, no card reaches the person, and the change goes on to land.
//!
//! A port of `work/copies/delegate/judgement.rs`'s `deciding_answers_the_asker_without_a_need`. The port drops the
//! feedback text, the ticket naming who answered and the decisions list: it reads Needs you, the question as its
//! page shows it, and the file in main.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const WAYS: &[u8] =
    b"offer = ['change']\n[defaults]\nquestions = 'up'\n[defaults.reaches]\nimplementation = 'decide'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";

#[test]
fn deciding_answers_the_builder_without_a_card() {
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
    let decide = Act::Decide { kind: "implementation", question: "Which behaviour?", options: &["Small", "Broad"] };
    d.next(Who::Charter("chat"), decide);
    d.next(Who::Charter("chat"), Act::Rest); // the landing wakes the chat
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    assert_eq!(d.needs(), [], "no card reaches the person");
    let [asked] = d.asked() else { panic!("one question asked: {:?}", d.asked()) };
    let answer = d.question(asked.to, asked.question).answer.expect("the builder's question was answered");
    assert!(answer.starts_with(b"Small"), "{:?}", String::from_utf8_lossy(&answer));
    assert!(d.task(change).done, "the change ended done: {:?}", d.task(change).result);
    assert_eq!(d.file(b"main", b"docs.md").as_deref(), Some(b"fixed".as_slice()));
}
