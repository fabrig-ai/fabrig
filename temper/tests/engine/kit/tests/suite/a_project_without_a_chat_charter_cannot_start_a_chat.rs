//! A project that writes its ways but keeps no chat charter still offers its ways, yet its person cannot start a
//! chat until the charter is written: the refusal names the file and the command that writes the stock's.
//!
//! A port of `work/copies.rs`'s `a_project_without_a_chat_charter_can_offer_ways_but_cannot_start_the_chat`. The
//! port reads the ways page and the start's refusal; the ways crate's `a_chat_needs_its_charter_unless_the_project_writes_another_or_takes_the_stock`
//! holds the rule's other rows, the written recipe that names another charter and the stock chat.
use temper_engine_kit::{Ask, CHAT, Who, deploy};

const WAYS: &[u8] = b"offer = ['change']\n";
const BUILD: &[u8] = b"+++\nsettings = 'implementer'\n+++\nBuild the examples.\n";
const REVIEW: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the examples.\n";
const CHAT_CHARTER: &[u8] = b"+++\nsettings = 'implementer'\n+++\nTalk the code through.\n";

#[test]
fn a_project_without_a_chat_charter_cannot_start_a_chat() {
    let mut d = deploy();
    let change = temper_engine_domain_world::starting::words_documents_way(b"change");
    d.add_way(&[
        (b".temper/ways.toml", WAYS),
        (b".temper/ways/change.toml", change.as_bytes()),
        (b".temper/charters/implementer.md", BUILD),
        (b".temper/charters/reviewer.md", REVIEW),
    ]);
    let offered: Vec<_> = d.ways().offered.iter().map(|way| way.name.clone()).collect();
    assert_eq!(offered, [Box::<[u8]>::from(b"change".as_slice())], "the project offers its way");
    let why = d.try_work(&CHAT, Ask::words("Talk it through")).expect_err("the project holds no chat charter");
    assert!(
        why.ends_with(
            "'s ways hold no chat charter: .temper/charters/chat.md; temper ctl charter copy chat writes the stock's"
        ),
        "the words name the file and the command: {why}"
    );
    d.add_way(&[(b".temper/charters/chat.md", CHAT_CHARTER)]);
    let chat = d.try_work(&CHAT, Ask::words("Talk it through")).expect("the chat starts once its charter is written");
    d.run_until_quiet();
    assert_eq!(d.task(chat).agent.as_deref(), Some(b"chat".as_slice()), "the chat acts by the project's charter");
    assert_eq!(d.instructed(Who::Charter("chat")), [Box::<[u8]>::from(b"Talk the code through.".as_slice())]);
}
