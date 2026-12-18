//! A reply's live text and the runs of calls around it, as the conversation draws and the terminal prints them.
use super::{fixtures, fixtures::first_run as f};
use jig_client::{
    contract as c,
    thread::{Limits, Reading, Thread},
};
use skein_lib::{List, Wall};
use skein_ui::{Role, Tree};

const CALLS: u32 = 16;
const TEXT: u32 = 4096;
const WRITING: &str = "▍";
const FIRST: &[u8] = b"The answer";
const WHOLE: &[u8] = b"The answer is forty-two.";

fn thread() -> Thread {
    let mut thread = Thread::new(1, &Limits { lines: CALLS, bytes: 65536, text: TEXT, live: TEXT });
    thread.reading = Some(Reading::Latest { known: 0 });
    thread
}

fn drawn(thread: &Thread) -> Tree {
    fixtures::chat::projected_tree(thread)
}

/// What the line terminal prints of the page.
fn printed(tree: &Tree) -> Box<[u8]> {
    let mut print = skein_ui_text::Print::new(&fixtures::tree_limits()).unwrap();
    skein_ui_text::render(tree, b"temper", None, &mut print);
    skein_lib::bytes::copy_of(print.text.as_slice())
}

fn committed(turns: &[&[c::Message]], words: &[(usize, &[u8])]) -> Thread {
    let mut thread = thread();
    let mut rows = List::with_capacity(CALLS);
    let mut position = 0_u64;
    for (at, messages) in turns.iter().enumerate() {
        for (before, said) in words {
            if *before == at {
                position = position.checked_add(1).unwrap();
                rows.push(super::documents::line(
                    position,
                    Wall::EPOCH,
                    c::Activity::Words {
                        message: position,
                        by: c::Requester::Person(1),
                        kind: c::MessageKind::Words,
                        words: f::text(said),
                    },
                ))
                .unwrap();
            }
        }
        position = position.checked_add(1).unwrap();
        let number = u32::try_from(at.checked_add(1).unwrap()).unwrap();
        rows.push(f::turn(position, 1, number, messages, TEXT)).unwrap();
    }
    thread.page(c::ActivityPage { rows, before: None, after: None, cut: false });
    thread
}

fn reply(words: &[u8]) -> [c::Message; 1] {
    [f::message(c::Speaker::Assistant, &[c::Block::Text(f::text(words))])]
}

fn disclosures(tree: &Tree) -> List<&[u8]> {
    let mut names = List::with_capacity(CALLS);
    for node in tree.nodes() {
        if node.role == Role::Disclosure {
            names.push(node.name.as_deref().expect("named call line")).unwrap();
        }
    }
    names
}

#[test]
fn the_terminal_prints_a_reply_with_its_cursor_until_its_turn_commits() {
    let mut last = 0;
    for live in [FIRST, WHOLE] {
        let page = printed(&drawn(&fixtures::chat::provisional_with_text(live)));
        let said = skein_lib::bytes::find(&page, b"Temper\n").expect("the assistant speaks");
        let from = said.checked_add(b"Temper\n".len()).unwrap();
        let cursor =
            skein_lib::bytes::find_from(&page, WRITING.as_bytes(), from).expect("the cursor follows the words");
        let words = page.get(from..cursor).unwrap().trim_ascii();
        assert_eq!(words, live);
        assert!(words.len() >= last, "the written words only grow");
        last = words.len();
    }
    let reply = reply(WHOLE);
    let page = printed(&drawn(&committed(&[&reply], &[])));
    assert!(skein_lib::bytes::find(&page, WHOLE).is_some());
    assert_eq!(skein_lib::bytes::find(&page, WRITING.as_bytes()), None, "a committed reply has no cursor");
}

#[test]
fn a_committed_turn_of_calls_alone_draws_no_cursor() {
    let wait = [f::message(c::Speaker::Assistant, &[f::call(1, b"wait", b"{}", None)])];
    let tree = drawn(&committed(&[&wait], &[]));
    assert_eq!(disclosures(&tree).as_slice(), [b"Waited".as_slice()]);
    assert_eq!(fixtures::find(&tree, Role::Status, WRITING.as_bytes()), None);
}

#[test]
fn the_persons_words_end_a_run_of_calls() {
    let read = [f::message(c::Speaker::Assistant, &[f::call(1, b"read_docs", br#"{"topic":"hold"}"#, None)])];
    let settings = [f::message(
        c::Speaker::Assistant,
        &[f::call(2, b"settings", br#"{"setting":{"kind":"template","number":2}}"#, None)],
    )];
    let together = committed(&[&read, &settings], &[]);
    assert_eq!(disclosures(&drawn(&together)).as_slice(), [b"Read 1 doc, checked settings".as_slice()]);
    let apart = committed(&[&read, &settings], &[(1, b"Check the template too")]);
    assert_eq!(disclosures(&drawn(&apart)).as_slice(), [b"Read the page hold".as_slice(), b"Checked template 2"]);
}
