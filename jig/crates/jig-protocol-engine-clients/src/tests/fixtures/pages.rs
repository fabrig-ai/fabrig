//! Core page literals independent of the shared wire records.
use super::inbox_document;
use jig_domain_core_vocabulary::{documents as d, reads};
use jig_domain_tasks as t;
use skein_lib::{List, Wall};
use smith_transcript::Record;

pub fn page(rows: List<reads::PageRow>) -> reads::Page {
    reads::Page { rows, before: None, next: None, cut: true, inbox_selection: None }
}
pub fn activity_page() -> reads::Page {
    let mut page = page(List::from_boxed(Box::new([
        reads::PageRow::Activity {
            line: activity_line(13, 31, 37),
            turn: Some(reads::PageTurn::Carried(turn_record(31, 37, 19, Some(0), 23, &[255, 0, 1]))),
        },
        reads::PageRow::Activity {
            line: activity_line(11, 41, 43),
            turn: Some(reads::PageTurn::Carried(turn_record(41, 43, 29, None, 47, &[128, 254]))),
        },
        reads::PageRow::Activity { line: activity_line(7, 53, 59), turn: Some(reads::PageTurn::Unread) },
    ])));
    page.next = Some(reads::Cursor::Store {
        scope: reads::Scope::Activity { task: 7 },
        after: Some(reads::Position::Owner(jig_domain_core_vocabulary::Key::Tasks(t::Key::Activity {
            task: 7,
            position: 7,
        }))),
    });
    page
}
fn activity_line(position: u64, attempt: u64, turn: u32) -> t::ActivityLine {
    t::ActivityLine {
        task: 7,
        position,
        at: Wall::from_nanos(17),
        line: t::Line::Turn { reply: 61, attempt, turn, read: Some(0) },
    }
}
fn turn_record(
    attempt: u64,
    turn: u32,
    spent: u64,
    read: Option<u64>,
    at: u64,
    transcript: &[u8],
) -> jig_domain_core_vocabulary::TurnRecord {
    jig_domain_core_vocabulary::TurnRecord {
        opens_window: false,
        task: 7,
        attempt,
        turn,
        spent,
        read,
        at: Wall::from_nanos(at),
        transcript: Box::from(transcript),
    }
}
pub fn oversized_turn_page() -> reads::Page {
    page(List::from_boxed(Box::new([reads::PageRow::Activity {
        line: activity_line(13, 31, 37),
        turn: Some(reads::PageTurn::TooLarge { spent: 19, read: Some(0), at: Wall::from_nanos(23), bytes: 8_388_609 }),
    }])))
}
pub fn history_page() -> reads::Page {
    page(List::from_boxed(Box::new([
        reads::PageRow::History(d::HistoryLine {
            task: 7,
            revision: 19,
            by: t::Party::Person(23),
            change: jig_domain_tasks::Change::Amended,
            reason: d::Text { bytes: Box::from("é".as_bytes()), cut: true },
            proposal: None,
            amendment: None,
            at: None,
        }),
        reads::PageRow::Attempt(d::AttemptLine {
            sources: None,
            task: 7,
            attempt: 2,
            claimed: Some(Wall::from_nanos(14)),
            started: Some(Wall::from_nanos(15)),
            ended: Some(Wall::from_nanos(19)),
            end: Some(t::EndKind::Finished),
            phases: Some(3),
        }),
        reads::PageRow::Hold(d::HoldLine {
            task: 7,
            position: 31,
            before: d::PriorPhase::Waiting,
            why: t::Hold::Deadline,
            source: None,
            ending: None,
            at: Wall::from_nanos(37),
        }),
    ])))
}
pub fn inbox_page(updates: bool) -> reads::Page {
    let source = inbox_document();
    let entries = if updates { source.updates } else { source.needs };
    let mut rows = List::with_capacity(entries.len());
    for row in &entries {
        rows.push(reads::PageRow::Inbox(row.clone())).expect("fixture rows");
    }
    let mut page = page(rows);
    page.inbox_selection = source.selection;
    page
}
pub fn notes_page() -> reads::Page {
    page(List::from_boxed(Box::new([reads::PageRow::Note(d::Note {
        number: 7,
        revision: 11,
        scope: d::NoteLocation::Resources {
            project: 13,
            scope: d::NoteScope {
                connector: 17,
                segments: List::from_boxed(Box::new([Box::from([255, b'/', 0])])),
                last: d::PatternEnd::Open(Box::from([128, 0])),
            },
        },
        description: d::Text { bytes: Box::from("é".as_bytes()), cut: false },
        body: d::Text { bytes: Box::from(b"body".as_slice()), cut: true },
        writer: jig_domain_notes::Author::Task { task: 19, attempt: 23 },
        tasks: List::from_boxed(Box::new([29, 31])),
        changed: Some(Wall::from_nanos(37)),
        acts: List::with_capacity(0),
        cut: true,
    })])))
}

/// A private section and call, with independent before/after literals.
pub fn private_transcript(projected: bool) -> Box<[u8]> {
    use smith_transcript::v8 as s;
    let system: &[u8] = if projected {
        b"## Preferences\n\nWithheld: shown to its person alone.\n\n## Shared\nPublic.\n"
    } else {
        b"## Preferences\n\n1. Secret.\n\n## Shared\nPublic.\n"
    };
    let input: &[u8] = if projected { b"{}" } else { b"{\"line\":\"Secret.\"}" };
    let result: &[u8] = if projected { b"Withheld: shown to its person alone." } else { b"Kept Secret." };
    let messages = List::from_boxed(Box::new([
        s::Message {
            role: s::Role::Assistant,
            blocks: List::from_boxed(Box::new([s::Block::Call(s::Call {
                id: Box::from(b"c1".as_slice()),
                name: Box::from(b"keep".as_slice()),
                input: Box::from(input),
                replay: None,
            })])),
        },
        s::Message {
            role: s::Role::User,
            blocks: List::from_boxed(Box::new([s::Block::Result(s::ToolResult {
                id: Box::from(b"c1".as_slice()),
                returned: s::Returned::Said(s::Said { text: Box::from(result), error: false }),
            })])),
        },
    ]));
    let turn = s::Turn {
        context_reference: None,
        system: Some(Box::from(system)),
        model: Box::from(b"model".as_slice()),
        effort: None,
        kind: s::TurnKind::Ordinary,
        opening: None,
        endpoint: Box::from(b"endpoint".as_slice()),
        dialect: 3,
        place: 1,
        usage: s::Usage { input: Some(11), output: Some(12), cache_read: None, cache_write: None, reasoning: None },
        spent: 15,
        jobs: 0,
        messages,
    };
    let mut writer = skein_lib::Writer::new(
        usize::try_from(turn.measure(&smith_transcript::CEILINGS).expect("bounded transcript")).unwrap(),
    );
    turn.write(&smith_transcript::CEILINGS, &mut writer).unwrap();
    writer.finish()
}

pub const SUMMARY_MARKER: &[u8] = b"private from a previous turn";

pub fn summary_turn(summary: bool, projected: bool) -> jig_domain_core_vocabulary::TurnRecord {
    use smith_transcript::v8 as s;
    let mut turn = smith_transcript::decode_archived(&s::CEILINGS, &private_transcript(projected)).unwrap();
    let json: &[u8] = if summary {
        br#"{"type":"reasoning","id":"rs_one","encrypted_content":"cipher","summary":[{"type":"summary_text","text":"private from a previous turn\nwith an escaped \"quote\""}]}"#
    } else {
        br#"{"type":"reasoning","id":"rs_one","encrypted_content":"cipher","summary":[]}"#
    };
    let mut envelope = skein_lib::Writer::new(json.len().checked_add(7).unwrap());
    envelope.put(&[0, 1, 3]).unwrap();
    envelope.put(&u32::try_from(json.len()).unwrap().to_be_bytes()).unwrap();
    envelope.put(json).unwrap();
    let message = turn.messages.get_mut(0).unwrap();
    let [call] = message.blocks.as_slice() else { panic!("one ordinary call") };
    message.blocks = List::from_boxed(Box::new([
        s::Block::Opaque(s::Opaque { dialect: 3, bytes: envelope.finish() }),
        call.clone(),
    ]));
    turn_record(31, 37, 19, Some(0), 23, &turn.encode(&s::CEILINGS).unwrap())
}

pub fn private() -> crate::Private {
    crate::Private {
        title: Box::from(b"Preferences".as_slice()),
        tools: List::from_boxed(Box::new([Box::from(b"keep".as_slice())])),
    }
}

pub fn private_activity(withheld: bool) -> reads::Page {
    let record = turn_record(31, 37, 19, Some(0), 23, &private_transcript(false));
    page(List::from_boxed(Box::new([reads::PageRow::Activity {
        line: activity_line(13, 31, 37),
        turn: Some(if withheld { reads::PageTurn::Withheld(record) } else { reads::PageTurn::Carried(record) }),
    }])))
}
