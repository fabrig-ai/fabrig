//! The paged-load seam: one terminal per page, the fenced and abandoned slots, malformed pages refused whole,
//! byte cuts and the census cursors.
#![expect(clippy::disallowed_macros, reason = "a fixture row carries a transcript of a chosen size")]
use crate::loads::{self, Cut, Failure, Limits, Loads, Request};
use crate::{CoreRange, Key, Range, Record, TurnRecord};
use core::mem::size_of;
use jig_domain_core as core_;
use jig_domain_core::tasks;
use skein_lib::{Queue, Token, Wall};

const LIMITS: Limits =
    Limits { read_bytes: 65_536, loads: 2, rows: 4, bytes: 1024, reply_bytes: 2048, transcript_bytes: 128 };
const WAITER: Token = Token::new(51);
const STARTUP: Token = Token::new(u64::MAX);

fn row(turn: u32, bytes: usize) -> Record {
    Record::Core(core_::Record::Core(core_::CoreRecord::Turn(TurnRecord {
        task: 1,
        attempt: 1,
        turn,
        spent: u64::from(turn),
        read: None,
        at: Wall::EPOCH,
        opens_window: false,
        transcript: vec![b'x'; bytes].into_boxed_slice(),
    })))
}

fn key(turn: u32) -> Key {
    Key::Core(core_::Key::Core(core_::CoreKey::Turn { task: 1, attempt: 1, turn }))
}

fn turns() -> Range {
    Range::Core(CoreRange::Turns { task: 1, attempt: 1 })
}

fn begin(loads: &mut Loads, after: Option<Key>, most: u32, out: &mut Queue<Request>) -> Token {
    let owner = loads::begin(loads, WAITER, turns(), after.clone(), most, out).expect("load admitted");
    assert_eq!(out.pop(), Some(Request::Load { owner, range: turns(), after, most, bytes: LIMITS.reply_bytes }));
    owner
}

#[test]
fn each_page_has_one_terminal_and_carries_the_pages_rows_and_cursor() {
    let mut loads = Loads::new(&LIMITS);
    let mut out = Queue::with_capacity(1);
    let mut after = None;
    let mut observed = 0;
    // Each page is the store's answer after the cursor: its rows, and the key to continue from.
    for (turns, next) in [([1, 2], Some(key(2))), ([3, 4], None)] {
        let owner = begin(&mut loads, after.clone(), 2, &mut out);
        let rows: Box<[Record]> = Box::new([row(turns[0], 1), row(turns[1], 1)]);
        loads::loaded(&mut loads, owner, rows.clone(), next.clone(), &mut out);
        let Request::Loaded { waiter, rows: found, next: found_next, cut } = out.pop().expect("page terminal") else {
            panic!("loaded");
        };
        assert_eq!(waiter, WAITER);
        assert_eq!(found, rows);
        assert_eq!(cut, None);
        assert_eq!(found_next, next);
        observed += found.len();
        loads::loaded(&mut loads, owner, Box::new([]), None, &mut out);
        loads::unloaded(&mut loads, owner, &mut out);
        assert!(out.is_empty(), "one terminal, including before reclaim");
        loads::reclaim(&mut loads);
        after = next;
    }
    assert_eq!(observed, 4);
    assert_eq!(after, None);
}

fn other(loads: &mut Loads, out: &mut Queue<Request>) -> Option<Token> {
    loads::begin(loads, Token::new(8), Range::Core(CoreRange::Deployment), None, 1, out)
}

#[test]
fn abandoned_io_keeps_capacity_until_its_real_terminal_and_old_tokens_are_fenced() {
    let limits = Limits { loads: 1, ..LIMITS };
    let mut loads = Loads::new(&limits);
    let mut out = Queue::with_capacity(1);
    let old = begin(&mut loads, None, 1, &mut out);
    loads::abandon(&mut loads, old);
    loads::reclaim(&mut loads);
    assert!(other(&mut loads, &mut out).is_none());
    loads::loaded(&mut loads, old, vec![row(1, 4)].into_boxed_slice(), None, &mut out);
    assert!(out.is_empty());
    assert!(other(&mut loads, &mut out).is_none(), "retired until reclaim");
    loads::reclaim(&mut loads);
    let new = begin(&mut loads, None, 1, &mut out);
    assert_ne!(old, new);
    loads::unloaded(&mut loads, old, &mut out);
    assert!(out.is_empty());
    // A store failure is the one terminal of the live load.
    loads::unloaded(&mut loads, new, &mut out);
    assert_eq!(out.pop(), Some(Request::Unloaded { waiter: WAITER, failure: Failure::Store }));
    loads::abandon(&mut loads, new);
    loads::unloaded(&mut loads, new, &mut out);
    assert!(out.is_empty());
}

#[test]
fn malformed_pages_are_refused_whole_before_any_row_is_delivered() {
    let landed =
        Record::Forge { row: Box::new(temper_engine_domain_forge::Stored::Landed { commit: [7; 32], task: 3 }) };
    let cases: [(Box<[Record]>, Option<Key>, Failure); 7] = [
        (Box::new([row(1, 0), row(1, 0)]), None, Failure::Order),
        (Box::new([row(2, 0), row(1, 0)]), None, Failure::Order),
        (Box::new([landed]), None, Failure::Range),
        (Box::new([row(1, 0)]), Some(key(2)), Failure::Cursor),
        (Box::new([]), Some(key(1)), Failure::Cursor),
        (Box::new([row(1, 0), row(2, 0), row(3, 0), row(4, 0), row(5, 0)]), None, Failure::Rows),
        (Box::new([row(1, 2048)]), None, Failure::Bytes),
    ];
    for (rows, next, expected) in cases {
        let mut loads = Loads::new(&LIMITS);
        let mut out = Queue::with_capacity(1);
        let owner = begin(&mut loads, None, 4, &mut out);
        loads::loaded(&mut loads, owner, rows, next, &mut out);
        assert_eq!(out.pop(), Some(Request::Unloaded { waiter: WAITER, failure: expected }));
        loads::loaded(&mut loads, owner, Box::new([row(1, 0)]), None, &mut out);
        assert!(out.is_empty());
    }
}

#[test]
fn byte_cut_keeps_the_whole_prefix_and_reports_exact_omissions_and_resume_cursor() {
    let slot = u32::try_from(size_of::<Record>()).expect("small fixed record");
    let limits = Limits { bytes: 2 * slot + 8, ..LIMITS };
    let mut loads = Loads::new(&limits);
    let mut out = Queue::with_capacity(1);
    let owner = begin(&mut loads, None, 4, &mut out);
    loads::loaded(&mut loads, owner, Box::new([row(1, 4), row(2, 4), row(3, 4), row(4, 4)]), None, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Loaded {
            waiter: WAITER,
            rows: Box::new([row(1, 4), row(2, 4)]),
            next: Some(key(2)),
            cut: Some(Cut { rows: 2, bytes: 2 * (u64::from(slot) + 4) })
        })
    );
    loads::reclaim(&mut loads);
    let owner = begin(&mut loads, Some(key(2)), 2, &mut out);
    loads::loaded(&mut loads, owner, Box::new([row(3, 129), row(4, 0)]), None, &mut out);
    assert_eq!(
        out.pop(),
        Some(Request::Loaded {
            waiter: WAITER,
            rows: Box::new([]),
            next: Some(key(2)),
            cut: Some(Cut { rows: 2, bytes: 2 * u64::from(slot) + 129 })
        }),
        "an oversized first row is explicit nonprogress, never a false end of range"
    );
}

fn census_range() -> Range {
    Range::Census(core_::Census {
        results: Box::new([core_::ReadResults { party: 8, after: 0 }, core_::ReadResults { party: 4, after: 0 }]),
        questions: Box::new([]),
    })
}

fn result_key(party: u64, position: u64) -> Key {
    Key::Core(core_::Key::Tasks(tasks::Key::Result { party, position }))
}

fn ended_read_key(task: u64, party: u64) -> Key {
    Key::Core(core_::Key::People(core_::people::Key::EndedRead { task, party }))
}

#[test]
fn a_census_cursor_behind_its_start_is_out_of_order() {
    let mut loads = Loads::new(&LIMITS);
    let mut out = Queue::with_capacity(1);
    for (after, next, expected) in [
        (result_key(4, 2), result_key(8, 3), Some(Failure::Order)),
        (result_key(8, 1), ended_read_key(5, 8), Some(Failure::Order)),
        (result_key(8, 2), result_key(8, 2), Some(Failure::Order)),
        (result_key(8, 2), result_key(8, 3), None),
        (result_key(8, 2), key(3), Some(Failure::Cursor)),
    ] {
        let owner =
            loads::begin(&mut loads, WAITER, census_range(), Some(after), 3, &mut out).expect("census cursor admitted");
        out.pop();
        loads::loaded(&mut loads, owner, Box::new([]), Some(next.clone()), &mut out);
        match expected {
            Some(failure) => assert_eq!(out.pop(), Some(Request::Unloaded { waiter: WAITER, failure })),
            None => assert_eq!(
                out.pop(),
                Some(Request::Loaded { waiter: WAITER, rows: Box::new([]), next: Some(next), cut: None })
            ),
        }
        loads::reclaim(&mut loads);
    }
}

// The diagnosis's unanswered question identity, already written in tasks v9.
const QUESTION_TASK: u64 = 6;
const QUESTION_LINE: u64 = 13;
const QUESTION_PAGE: u32 = 1; // One exact question activity row.

fn question_census() -> Range {
    Range::Census(core_::Census {
        questions: Box::new([(QUESTION_TASK, QUESTION_LINE)]),
        results: Box::new([core_::ReadResults { party: 1, after: 0 }]),
    })
}

fn question_activity(task: u64, position: u64) -> Record {
    Record::Core(core_::Record::Tasks(tasks::Stored::Activity(tasks::ActivityLine {
        task,
        position,
        at: Wall::EPOCH,
        line: tasks::Line::Words {
            message: 1,
            by: tasks::Party::Task(7),
            kind: tasks::MessageKind::Question,
            words: b"ship?".as_slice().into(),
        },
    })))
}

#[test]
fn a_census_takes_its_named_question_activity_and_refuses_any_other() {
    for (task, position, expected) in [
        (QUESTION_TASK, QUESTION_LINE, None),
        (QUESTION_TASK, QUESTION_LINE - 1, Some(Failure::Range)),
        (QUESTION_TASK + 1, QUESTION_LINE, Some(Failure::Range)),
    ] {
        let mut loads = Loads::new(&LIMITS);
        let mut out = Queue::with_capacity(1);
        let owner = loads::begin(&mut loads, WAITER, question_census(), None, QUESTION_PAGE, &mut out)
            .expect("question census admitted");
        out.pop();
        let record = question_activity(task, position);
        loads::loaded(&mut loads, owner, Box::new([record.clone()]), None, &mut out);
        let terminal = match expected {
            None => Request::Loaded { waiter: WAITER, rows: Box::new([record]), next: None, cut: None },
            Some(failure) => Request::Unloaded { waiter: WAITER, failure },
        };
        assert_eq!(out.pop(), Some(terminal), "activity {task}:{position}");
    }
}

#[test]
fn startup_keeps_fitting_rows_without_record_membership_order_or_cursor_agreement_rules() {
    let limits = Limits { bytes: 16_384, reply_bytes: 16_384, ..LIMITS };
    let mut loads = Loads::new(&limits);
    let mut out = Queue::with_capacity(1);
    let range = Range::Core(CoreRange::Calls);
    let cursor = Key::Core(core_::Key::Core(core_::CoreKey::Call(core_::CallKey {
        task: 0,
        attempt: 0,
        completion: 0,
        position: 0,
    })));
    let owner = loads::begin(&mut loads, STARTUP, range, None, 4, &mut out).expect("valid bounded fixture");
    out.pop();
    let rows: Box<[Record]> = Box::new([row(2, 0), row(1, 0), row(1, 0)]);
    loads::loaded(&mut loads, owner, rows.clone(), Some(cursor.clone()), &mut out);
    assert_eq!(out.pop(), Some(Request::Loaded { waiter: STARTUP, rows, next: Some(cursor), cut: None }));
    loads::unloaded(&mut loads, owner, &mut out);
    assert!(out.is_empty());
}
