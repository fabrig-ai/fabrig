use crate::{
    Address,
    pages::{self, Event, Pages, Request},
    tests::fixtures::{self, PROJECT, chat as f},
};
use jig_client::{Client, Readable, Readout, Told, contract as c};
use skein_lib::{Env, List, Queue};

const CHAT: Address = Address::Chat { task: f::TASK };
const TALK: Address = Address::Talk { project: PROJECT, task: f::TASK };
const OLDER: u64 = 1;
const TAIL: u64 = 2;

fn open(env: &Env<crate::Limits>, client: &Client, address: Address, thinking: bool) -> (Pages, Queue<Request>) {
    let mut pages = Pages::new();
    let mut out = Queue::uncapped();
    if thinking {
        pages.enable_chat_thinking();
    }
    pages::step(&mut pages, env, client, Event::Went { address }, &mut out);
    (pages, out)
}

fn earlier_cursor() -> c::Cursor {
    let bytes = b"older";
    c::Cursor::new(bytes.as_slice().into(), u32::try_from(bytes.len()).unwrap()).unwrap()
}

fn activity(rows: List<c::DecodedActivityLine>, before: Option<c::Cursor>) -> Readout {
    Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage {
        rows,
        before,
        after: None,
        cut: false,
    }))))
}

fn deliver(env: &Env<crate::Limits>, client: &Client, pages: &mut Pages, page: Readout, out: &mut Queue<Request>) {
    let handle = pages.chat().expect("conversation").activity;
    pages::step(pages, env, client, Event::Told { told: Told::Page { handle, page } }, out);
}

fn next_activity(out: &mut Queue<Request>) -> c::Read {
    while let Some(request) = out.pop() {
        if let Request::Client(jig_client::Event::Read {
            read: Readable::Jig(read @ c::Read::Activity { .. }), ..
        }) = request
        {
            return read;
        }
    }
    panic!("the conversation requests an activity page");
}

#[test]
fn chat_and_talk_keep_the_hosts_thinking_selection() {
    let fixture = f::opened();
    let env = fixtures::env(&fixtures::limits());
    let cursor = earlier_cursor();
    for (address, thinking) in [(CHAT, false), (CHAT, true), (TALK, true)] {
        let (mut pages, mut out) = open(&env, &fixture.client, address, thinking);
        assert_eq!(next_activity(&mut out), c::Read::Activity { task: f::TASK, before: None, thinking });
        let page = activity(List::with_capacity(0), Some(cursor.clone()));
        deliver(&env, &fixture.client, &mut pages, page, &mut out);
        assert_eq!(
            next_activity(&mut out),
            c::Read::Activity { task: f::TASK, before: Some(cursor.clone()), thinking }
        );
    }
}

fn text(bytes: &[u8]) -> c::Text {
    c::Text::new(bytes.into(), u32::try_from(bytes.len()).unwrap()).unwrap()
}

fn committed(position: u64, line: c::Activity) -> c::DecodedActivityLine {
    c::DecodedActivityLine {
        source: Box::new(c::ActivityLine { task: f::TASK, position, at: fixtures::NOW, line }),
        decoded: None,
    }
}

fn answer() -> c::DecodedActivityLine {
    let name = c::TurnName { attempt: f::ATTEMPT, number: 1 };
    let mut row =
        committed(TAIL, c::Activity::Turn { reply: TAIL, attempt: name.attempt, turn: name.number, read: None });
    row.decoded = Some(c::ArchivedTurn {
        task: f::TASK,
        name,
        cumulative: 0,
        read: None,
        at: fixtures::NOW,
        turn: c::TurnRead::Decoded(c::Turn {
            context_reference: None,
            messages: List::from_boxed(Box::new([c::Message {
                speaker: c::Speaker::Assistant,
                blocks: List::from_boxed(Box::new([c::Block::Thinking(text(b"S")), c::Block::Text(text(b"A"))])),
            }])),
            kind: c::TurnKind::Ordinary,
            used: c::Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
            spent: 0,
            read_through: None,
            cut: false,
            llm: None,
        }),
    });
    row
}

#[test]
fn a_summary_cannot_displace_an_ordinary_opening_row() {
    let fixture = f::opened();
    let mut limits = fixtures::limits();
    // Two rows, one message, one ordinary block, and a byte of text per row.
    // The summary initially uses exactly the older row's room.
    limits.window_bytes = Some(u64::from(c::LINE_ROOM) * 4 + 2);
    let env = fixtures::env(&limits);
    let (mut pages, mut out) = open(&env, &fixture.client, CHAT, true);
    out.clear();
    let cursor = earlier_cursor();
    let latest = activity(List::from_boxed(Box::new([answer()])), Some(cursor.clone()));
    deliver(&env, &fixture.client, &mut pages, latest, &mut out);
    assert_eq!(next_activity(&mut out), c::Read::Activity { task: f::TASK, before: Some(cursor), thinking: true });
    let said = committed(
        OLDER,
        c::Activity::Words {
            message: OLDER,
            by: c::Requester::Deployment { project: PROJECT },
            kind: c::MessageKind::Words,
            words: text(b"Q"),
        },
    );
    deliver(&env, &fixture.client, &mut pages, activity(List::from_boxed(Box::new([said])), None), &mut out);
    let rows = &pages.chat().unwrap().thread.lines.rows;
    let [tail, older] = rows.as_slice() else { panic!("both ordinary rows fit") };
    assert_eq!(older.source.position, OLDER);
    let (_, turn) = tail.decoded_turn().unwrap();
    let message = turn.messages.get(0).unwrap();
    assert_eq!(message.blocks.as_slice(), &[c::Block::Text(text(b"A"))]);
}
