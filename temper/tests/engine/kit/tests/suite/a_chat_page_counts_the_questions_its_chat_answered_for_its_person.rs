//! A copy chat judges two questions of its builder where its project's table decides: each judgement answers the
//! builder, no card reaches the person, and the chat's page counts the two as answered, with none waiting.
//!
//! A port of `work/copies/delegate.rs`'s `a_copy_read_counts_the_two_questions_the_chat_answered`. The port drops
//! the decisions' rows and the feedback's words: it reads the answers the builder heard, Needs you, and the work
//! the chat's page lists.
use temper_engine_kit::{Act, Ask, CHAT, Who, deploy};

const WAYS: &[u8] =
    b"offer = ['change']\n[defaults]\nquestions = 'up'\n[defaults.reaches]\nimplementation = 'decide'\n";
const CHANGE: &[u8] = b"takes = ['words']\nheadline = 'Change'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'implementer' }\ncontract = 'change'\n";
const CHAT_WORDS: &[u8] = b"+++\nsettings = 'chat'\n+++\nRead the brief, then name the risk.\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the change as asked.\n";

#[test]
fn a_chat_page_counts_the_questions_its_chat_answered_for_its_person() {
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
    d.hold_landings(true); // the change stays live, as the chat's page lists it
    for question in ["Which behaviour should we keep?", "Can we make the same choice for the tests?"] {
        d.next(Who::Charter("implementer"), Act::Ask(question));
        let decide = Act::Decide { kind: "implementation", question: "Which behaviour?", options: &["Small", "Broad"] };
        d.next(Who::Charter("chat"), decide);
    }
    let change = d.accept_offer(chat, 1);
    d.run_until_quiet();
    let asked = d.asked().to_vec();
    assert_eq!(asked.len(), 2, "two questions asked: {asked:?}");
    for asked in asked {
        let answer = d.question(asked.to, asked.question).answer.expect("the builder's question was answered");
        assert!(answer.starts_with(b"Small"), "{:?}", String::from_utf8_lossy(&answer));
    }
    assert_eq!(d.needs(), [], "no card reaches the person");
    let [work] = d.chat_page(chat).started.try_into().expect("one work on the page");
    assert_eq!((work.task, work.answered), (change, 2), "the page counts the two answers");
    assert_eq!(work.waiting, [], "none waits for the person");
}
