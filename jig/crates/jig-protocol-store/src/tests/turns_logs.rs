//! New turns use compressed payload logs, with the same reads as retained files (protocol/store/logs.md, 5).
use super::fixtures::{self, LIVE};
use crate::{Event, Request, Store, TranscriptRead, Write, codec, keys, logs};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::engine::store as engine_store;
use jig_domain_core_vocabulary::{CoreRecord, Record, TurnRecord, reads};
use skein_lib::{List, Queue, Token};

const OWNER: Token = Token::new(801);
fn own(store: &mut Store, key: keys::Own) -> Option<Box<[u8]>> {
    fixtures::get_kv(store, &keys::encode_own(&key, fixtures::KEY_LIMIT).unwrap())
}
fn submit(store: &mut Store, turns: &[TurnRecord]) {
    let number = store.stores.store.last().checked_add(1).unwrap();
    let mut writes = List::with_capacity(4);
    writes.push(fixtures::header(number)).unwrap();
    for turn in turns {
        writes.push(Write::Save(Record::Core(CoreRecord::Turn(turn.clone())))).unwrap();
    }
    fixtures::committed(store, writes.into_boxed());
}
fn opened() -> Store {
    let mut store = fixtures::opened();
    fixtures::committed(&mut store, Box::new([fixtures::header(1)]));
    store
}
fn end(store: &mut Store) -> u64 {
    let bytes = fixtures::get_kv(store, &logs::extent_key(logs::turns(LIVE).unwrap())).unwrap();
    logs::extent(&bytes).unwrap()
}
fn length(store: &Store, turn: &TurnRecord) -> u64 {
    store.stores.store.frame(&codec::core::turn(turn, &store.codec_limits).unwrap()).unwrap().len()
}
fn ask(store: &mut Store, disk: Option<&[u8]>, request: Request) -> Box<[Event]> {
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(store, &fixtures::env(), request, &mut above, &mut below);
    if !above.is_empty() {
        return fixtures::events(&mut above);
    }
    if let Some(disk) = disk {
        return super::transcripts::answer_reads(store, below, disk, 4096);
    }
    for _ in 0_u32..128 {
        assert!(below.store.is_empty() && below.transcripts.is_empty());
        crate::fire(store, &fixtures::env(), &mut above, &mut below);
        if !above.is_empty() {
            return fixtures::events(&mut above);
        }
    }
    panic!("memory turns read must settle");
}
fn transcript(read: TranscriptRead, rows: u32, bytes: u64) -> Request {
    Request::Transcript { owner: OWNER, read, rows, bytes }
}
fn page(events: Box<[Event]>) -> (Box<[TurnRecord]>, Option<u64>, Option<u32>) {
    let mut events = events.into_iter();
    let Some(Event::Turns { owner: OWNER, turns, next, cut }) = events.next() else { panic!("turns page") };
    assert!(events.next().is_none());
    (turns, next, cut)
}
fn turns() -> [TurnRecord; 3] {
    [
        fixtures::window_turn(LIVE, 1, 1, b"old"),
        fixtures::window_turn(LIVE, 2, 1, b"one"),
        fixtures::turn(LIVE, 2, 2, b"two"),
    ]
}

#[test]
fn new_turns_append_bodies_and_keep_window_and_first_attempt_places() {
    let mut store = opened();
    let turns = turns();
    let first = length(&store, &turns[0]);
    let second = length(&store, &turns[1]);
    submit(&mut store, &turns[..2]);
    submit(&mut store, &turns[2..]);
    assert_eq!(end(&mut store), first.checked_add(second).unwrap().checked_add(length(&store, &turns[2])).unwrap());
    assert_eq!(own(&mut store, keys::Own::Transcript { task: LIVE }), None);
    let row = own(&mut store, keys::Own::TurnLog { task: LIVE }).unwrap();
    assert_eq!(codec::component::TurnLog::decode(&row).unwrap().window, Some(first));
    for (attempt, offset) in [(1, 0), (2, first)] {
        let row = own(&mut store, keys::Own::LogAttempt { task: LIVE, attempt }).unwrap();
        assert_eq!(codec::component::LogAttempt::decode(&row).unwrap().first, offset);
    }
    let mut above = Queue::uncapped();
    let mut below = Queue::uncapped();
    skein_kv::down(
        &mut store.stores.store,
        &crate::memory_env(store.limits.store),
        skein_kv::Request::ReadLog {
            owner: OWNER,
            log: logs::turns(LIVE).unwrap(),
            at: 0,
            direction: skein_kv::Direction::Forward,
            max: 4096,
            rows: u32::MAX,
        },
        &mut above,
        &mut below,
    );
    let Some(skein_kv::Event::LogRead { records, next: None, .. }) = above.pop() else { panic!("log records") };
    assert_eq!(records.len(), turns.len());
    for (record, turn) in records.iter().zip(&turns) {
        assert_eq!(record.record.as_deref(), Some(codec::core::turn(turn, &store.codec_limits).unwrap().as_ref()));
    }
    let repeated = fixtures::turn(LIVE, 2, 3, &[b'x'; 1024]);
    assert!(length(&store, &repeated) < 1024, "skein's framing compresses the body");
}

#[test]
fn a_new_component_starts_with_both_memory_stores_cold() {
    const PAGE_ROWS: u32 = 1; // The fixture's one turn.
    const PAGE_BYTES: u64 = 4096; // Room for the turn's whole body.
    const SECRET_RECORD_BYTES: u32 = 1; // The secrets fixture admits a one-byte record.
    const SECRET_LOG: u64 = 1;
    let mut store = opened();
    submit(&mut store, &[fixtures::window_turn(LIVE, 1, 1, b"remembered")]);
    let read = TranscriptRead::Page { task: LIVE, backwards: false, after: None };
    page(ask(&mut store, None, transcript(read, PAGE_ROWS, PAGE_BYTES)));
    let mut stores = store.into_stores();
    // Secrets normally have no payload logs; give the test store one to warm it too.
    stores.secrets.logs(skein_kv::LogRule { prefix: Box::from(&b"test-extent/"[..]) });
    let frame = stores.secrets.frame(b"s").expect("secret fixture frame fits");
    let env = crate::memory_env(fixtures::store_limits().secrets);
    let mut above = Queue::uncapped();
    let mut below = Queue::uncapped();
    skein_kv::down(
        &mut stores.secrets,
        &env,
        skein_kv::Request::Commit { owner: OWNER, ops: Box::new([skein_kv::Op::Append { log: SECRET_LOG, frame }]) },
        &mut above,
        &mut below,
    );
    skein_kv::down(
        &mut stores.secrets,
        &env,
        skein_kv::Request::ReadLog {
            owner: OWNER,
            log: SECRET_LOG,
            at: 0,
            direction: skein_kv::Direction::Forward,
            max: SECRET_RECORD_BYTES,
            rows: PAGE_ROWS,
        },
        &mut above,
        &mut below,
    );
    assert!(stores.store.kept_reads() > 0);
    assert!(stores.secrets.kept_reads() > 0);
    let stores = fixtures::over(stores).into_stores();
    assert_eq!((stores.store.kept_reads(), stores.secrets.kept_reads()), (0, 0));
}

#[test]
fn log_read_kinds_match_files_and_keep_directional_offset_cursors() {
    let turns = turns();
    let (mut file, _) = fixtures::opened_with_transcripts();
    let number = 2;
    let writes = Box::new([
        fixtures::header(number),
        Write::Save(Record::Core(CoreRecord::Turn(turns[0].clone()))),
        Write::Save(Record::Core(CoreRecord::Turn(turns[1].clone()))),
        Write::Save(Record::Core(CoreRecord::Turn(turns[2].clone()))),
    ]);
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(&mut file, &fixtures::env(), fixtures::commit(number, writes), &mut above, &mut below);
    let disk = fixtures::written(&mut file, below, &turns);
    let mut log = opened();
    submit(&mut log, &turns);
    for read in [
        TranscriptRead::Window { task: LIVE, attempt: 2, turn: 1, after: None, limits: None },
        TranscriptRead::Turn { task: LIVE, attempt: 2, turn: 2 },
        TranscriptRead::Page { task: LIVE, backwards: false, after: None },
        TranscriptRead::Page { task: LIVE, backwards: true, after: None },
    ] {
        let expected = page(ask(&mut file, Some(&disk), transcript(read, 2, 4096)));
        let got = page(ask(&mut log, None, transcript(read, 2, 4096)));
        assert_eq!(got.0, expected.0);
        assert_eq!(got.2, expected.2);
        assert_eq!(got.1.is_some(), expected.1.is_some());
    }
    for backwards in [false, true] {
        let mut after = None;
        for expected in if backwards { [2, 1, 0] } else { [0, 1, 2] } {
            let (got, next, cut) =
                page(ask(&mut log, None, transcript(TranscriptRead::Page { task: LIVE, backwards, after }, 1, 4096)));
            assert_eq!(got.as_ref(), &turns[expected..=expected]);
            assert_eq!(cut, None);
            after = next;
        }
        assert_eq!(after, None);
    }
    let (_, next, _) = page(ask(
        &mut log,
        None,
        transcript(TranscriptRead::Window { task: LIVE, attempt: 2, turn: 1, after: None, limits: None }, 1, 4096),
    ));
    let (got, next, _) = page(ask(
        &mut log,
        None,
        transcript(TranscriptRead::Window { task: LIVE, attempt: 2, turn: 1, after: next, limits: None }, 1, 4096),
    ));
    assert_eq!(got.as_ref(), &turns[2..]);
    assert_eq!(next, None);
}

const WIDE: u32 = 4_096;
const NARROW: u32 = 1_024;
const KEPT: usize = 3_000;
const FITS: usize = 1_000;
const ROOM: u64 = 4_096;
const PARTY_ROOM: u64 = 65_536;

fn install(store: &mut Store, transcript_bytes: u32) {
    let core = store.limits.core;
    store.install_limits(&core, fixtures::APPLICATION, transcript_bytes).unwrap();
}

fn party_scene(file: bool, transcript: &[u8]) -> (Store, Box<[u8]>) {
    party_scene_with(file, &[fixtures::window_turn(LIVE, 1, 1, b"one"), fixtures::turn(LIVE, 1, 2, transcript)])
}

fn party_scene_with(file: bool, turns: &[TurnRecord; 2]) -> (Store, Box<[u8]>) {
    let mut store = fixtures::opened();
    install(&mut store, WIDE);
    let mut writes = List::with_capacity(4);
    writes.push(fixtures::header(1)).unwrap();
    let Record::Tasks(jig_domain_tasks::Stored::Ended(mut owner)) =
        fixtures::ended_of(LIVE, jig_domain_tasks::Party::Person(fixtures::ALICE))
    else {
        panic!("ended task")
    };
    owner.activity = 2;
    writes.push(fixtures::save(Record::Tasks(jig_domain_tasks::Stored::Ended(owner)))).unwrap();
    for turn in 1..=2 {
        writes
            .push(fixtures::save(Record::Tasks(jig_domain_tasks::Stored::Activity(jig_domain_tasks::ActivityLine {
                task: LIVE,
                position: u64::from(turn),
                at: skein_lib::Wall::EPOCH,
                line: jig_domain_tasks::Line::Turn { reply: u64::from(turn), attempt: 1, turn, read: None },
            }))))
            .unwrap();
    }
    if file {
        fixtures::committed_with_places(&mut store, writes.into_boxed(), &[LIVE]);
    } else {
        fixtures::committed(&mut store, writes.into_boxed());
    }
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(
            2,
            Box::new([
                fixtures::header(2),
                fixtures::save(Record::Core(CoreRecord::Turn(turns[0].clone()))),
                fixtures::save(Record::Core(CoreRecord::Turn(turns[1].clone()))),
            ]),
        ),
        &mut above,
        &mut below,
    );
    let disk = if file { fixtures::written(&mut store, below, turns) } else { Box::new([]) };
    (store, disk)
}

#[test]
fn activity_and_party_turn_answers_match_files_including_oversize_evidence() {
    let (mut file, disk) = party_scene(true, &[b'x'; 1_024]);
    let (mut log, _) = party_scene(false, &[b'x'; 1_024]);
    let mut range = fixtures::read(fixtures::ALICE, reads::Scope::Turn { task: LIVE, attempt: 1, turn: 2 });
    range.bytes = 65_536;
    let events = ask(&mut log, None, Request::Read { owner: OWNER, range });
    let [Event::Read { result: engine_store::Answer::Rows(engine_store::Rows::Read { rows, .. }), .. }] =
        events.as_ref()
    else {
        panic!("sized turn")
    };
    let tight = rows.first().unwrap().owned_bytes().unwrap().checked_sub(1).unwrap();
    for backwards in [false, true] {
        for bytes in [65_536, tight, 1] {
            for scope in [reads::Scope::Activity { task: LIVE }, reads::Scope::Turn { task: LIVE, attempt: 1, turn: 2 }]
            {
                let mut range = fixtures::read(fixtures::ALICE, scope);
                range.backwards = backwards;
                range.bytes = bytes;
                let expected = ask(&mut file, Some(&disk), Request::Read { owner: OWNER, range: range.clone() });
                let got = ask(&mut log, None, Request::Read { owner: OWNER, range });
                let ([Event::Read { result: got, .. }], [Event::Read { result: expected, .. }]) =
                    (got.as_ref(), expected.as_ref())
                else {
                    panic!("party read answers")
                };
                if bytes == 65_536 {
                    let engine_store::Answer::Rows(engine_store::Rows::Read { rows, .. }) = expected else {
                        panic!("complete page: {expected:?}")
                    };
                    assert!(!rows.is_empty(), "complete turns page");
                    for row in rows {
                        let record = row.related.as_ref().unwrap_or(&row.value);
                        let Record::Core(CoreRecord::Turn(_)) = record else { panic!("joined turn: {row:?}") };
                    }
                }
                super::history_logs::equal(got, expected);
            }
        }
    }
}

fn display_window(after: Option<u64>, row_bytes: u32, bytes: u32) -> TranscriptRead {
    TranscriptRead::Window {
        task: LIVE,
        attempt: 1,
        turn: 1,
        after,
        limits: Some(crate::WindowPage { row_bytes, bytes, turn_overhead: TURN_SLOT }),
    }
}

const TURN_SLOT: u32 = 32;
const LATER_WORDS: &[u8] = &[b'x'; 800];

fn display_turns(summary: &str) -> [TurnRecord; 2] {
    use smith_protocol_channel_fixtures::transcript::responses_turn;
    [
        fixtures::window_turn(LIVE, 1, 1, &responses_turn(b"the first turn", summary, 1)),
        fixtures::turn(LIVE, 1, 2, LATER_WORDS),
    ]
}

#[test]
fn file_and_log_windows_fit_ordinary_payloads_but_advance_by_physical_extent() {
    use smith_protocol_channel_fixtures::transcript::SUMMARY_MARKER;

    let ordinary = display_turns("");
    let enriched = display_turns(SUMMARY_MARKER);
    let payload = u32::try_from(ordinary[0].transcript.len()).unwrap();
    let later = u32::try_from(ordinary[1].transcript.len()).unwrap();
    let first_page = payload + TURN_SLOT;
    let full_page = first_page + later + TURN_SLOT;
    assert!(enriched[0].transcript.len() > ordinary[0].transcript.len());

    for file in [true, false] {
        for source in [&ordinary, &enriched] {
            let (mut store, disk) = party_scene_with(file, source);
            let first_frame = wrapped_bytes(&store, &ordinary[0]);
            let budget = first_frame + wrapped_bytes(&store, &ordinary[1]);
            let cursor = if file { wrapped_bytes(&store, &source[0]) } else { length(&store, &source[0]) };
            let disk = file.then_some(disk.as_ref());
            let read = display_window(None, later, full_page);
            assert_eq!(
                page(ask(&mut store, disk, transcript(read, 2, budget))),
                (Box::from(ordinary.as_slice()), None, None)
            );

            let expected = Box::from(&ordinary[..1]);
            let read = display_window(None, payload, first_page);
            assert_eq!(page(ask(&mut store, disk, transcript(read, 2, first_frame))), (expected, Some(cursor), None));
            let read = display_window(Some(cursor), later, later + TURN_SLOT);
            assert_eq!(
                page(ask(&mut store, disk, transcript(read, 2, budget))),
                (Box::from(&ordinary[1..]), None, None)
            );

            let (turns, next, cut) =
                page(ask(&mut store, disk, transcript(display_window(None, payload - 1, first_page), 2, budget)));
            assert_eq!((turns.len(), next, cut), (1, Some(cursor), Some(payload)));
            assert_eq!(turns[0].turn, 1);
            assert!(turns[0].transcript.is_empty());
        }
    }
}

fn wrapped_bytes(store: &Store, turn: &TurnRecord) -> u64 {
    u64::try_from(crate::transcripts::frame::encode(turn, &store.codec_limits).unwrap().len()).unwrap()
}

fn read_activity(
    store: &mut Store,
    disk: Option<&[u8]>,
    rows: u32,
    bytes: u64,
) -> (Box<[reads::Row]>, Option<reads::Position>) {
    let mut range = fixtures::read(fixtures::ALICE, reads::Scope::Activity { task: LIVE });
    range.rows = rows;
    range.bytes = bytes;
    let events = ask(store, disk, Request::Read { owner: OWNER, range });
    let Some(Event::Read { result: engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }), .. }) =
        events.into_iter().next()
    else {
        panic!("activity page")
    };
    (rows, next)
}

fn evidence(row: &reads::Row) -> &[u8] {
    let Record::Core(CoreRecord::Turn(turn)) = row.related.as_ref().unwrap_or(&row.value) else {
        panic!("joined turn evidence: {row:?}");
    };
    &turn.transcript
}

#[test]
fn an_activity_page_reclaims_earlier_display_room_for_a_later_ordinary_row() {
    use smith_protocol_channel_fixtures::transcript::SUMMARY_MARKER;

    let ordinary = display_turns("");
    let enriched = display_turns(SUMMARY_MARKER);
    for file in [true, false] {
        let (mut cleared, cleared_disk) = party_scene_with(file, &ordinary);
        let (mut archived, archived_disk) = party_scene_with(file, &enriched);
        let cleared_disk = file.then_some(cleared_disk.as_ref());
        let archived_disk = file.then_some(archived_disk.as_ref());
        let (expected, next) = read_activity(&mut cleared, cleared_disk, 2, PARTY_ROOM);
        assert_eq!((expected.len(), &next), (2, &None));
        let exact = expected.first().unwrap().owned_bytes().unwrap() + expected.get(1).unwrap().owned_bytes().unwrap();
        let (first, cursor) = read_activity(&mut archived, archived_disk, 1, exact);
        assert_eq!(evidence(&first[0]), enriched[0].transcript.as_ref(), "spare workspace holds display");
        assert!(cursor.is_some());
        let (both, cursor) = read_activity(&mut archived, archived_disk, 2, exact);
        assert_eq!((both, cursor), (expected, next), "keep both ordinary rows, not display in the prefix");
        let (with_surplus, next) = read_activity(&mut archived, archived_disk, 2, PARTY_ROOM);
        assert_eq!(with_surplus.len(), 2);
        assert_eq!(next, None);
        assert_eq!(evidence(&with_surplus[0]), enriched[0].transcript.as_ref());

        let scope = reads::Scope::Turn { task: LIVE, attempt: 1, turn: 1 };
        let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }) =
            party_read(&mut cleared, cleared_disk, scope.clone(), PARTY_ROOM)
        else {
            panic!("ordinary point")
        };
        let exact = rows[0].owned_bytes().unwrap();
        for (bound, body) in [(exact, &ordinary[0].transcript), (PARTY_ROOM, &enriched[0].transcript)] {
            let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next: None }) =
                party_read(&mut archived, archived_disk, scope.clone(), bound)
            else {
                panic!("ordinary point within its bound")
            };
            assert_eq!(evidence(&rows[0]), body.as_ref());
        }
    }
}

fn reopen_narrower(store: Store) -> Store {
    let mut store = fixtures::reopen(store);
    let events = fixtures::run(
        &mut store,
        Request::Open {
            purpose: crate::Purpose::Serve,
            owner: OWNER,
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    let Some(Event::Opened { last: 2, .. }) = events.first() else { panic!("reopen: {events:?}") };
    install(&mut store, NARROW);
    store
}

fn window(limits: Option<crate::WindowPage>) -> TranscriptRead {
    TranscriptRead::Window { task: LIVE, attempt: 1, turn: 1, after: None, limits }
}

fn party_read(store: &mut Store, disk: Option<&[u8]>, scope: reads::Scope, bytes: u64) -> engine_store::Answer {
    let mut range = fixtures::read(fixtures::ALICE, scope);
    range.bytes = bytes;
    let mut events = ask(store, disk, Request::Read { owner: OWNER, range }).into_iter();
    let Some(Event::Read { owner: OWNER, result }) = events.next() else { panic!("party read") };
    assert!(events.next().is_none());
    result
}

#[test]
fn lowering_the_write_bound_keeps_committed_turns_readable() {
    let payload = [b'x'; KEPT];
    let kept = fixtures::turn(LIVE, 1, 2, &payload);
    for file in [true, false] {
        let (store, disk) = party_scene(file, &payload);
        let mut store = reopen_narrower(store);
        let disk = file.then_some(disk.as_ref());
        let (turns, next, cut) = page(ask(&mut store, disk, transcript(window(None), 2, ROOM)));
        assert_eq!(turns.get(1), Some(&kept));
        assert_eq!((next, cut), (None, None));
        for scope in [reads::Scope::Turn { task: LIVE, attempt: 1, turn: 2 }, reads::Scope::Activity { task: LIVE }] {
            let result = party_read(&mut store, disk, scope, PARTY_ROOM);
            let engine_store::Answer::Rows(engine_store::Rows::Read { rows, .. }) = result else {
                panic!("complete party read: {result:?}");
            };
            let record = Record::Core(CoreRecord::Turn(kept.clone()));
            let mut found = false;
            for row in &rows {
                found |= row.related.as_ref().unwrap_or(&row.value) == &record;
            }
            assert!(found, "the party read carries the kept turn");
        }
    }
}

#[test]
fn a_kept_turn_between_bounds_still_cuts_or_names_its_size() {
    let payload = [b'x'; KEPT];
    let mut kept = fixtures::turn(LIVE, 1, 2, &payload);
    kept.transcript = Box::new([]);
    for file in [true, false] {
        let (store, disk) = party_scene(file, &payload);
        let mut store = reopen_narrower(store);
        let disk = file.then_some(disk.as_ref());
        let scope = reads::Scope::Turn { task: LIVE, attempt: 1, turn: 2 };
        let engine_store::Answer::Rows(engine_store::Rows::Read { rows, .. }) =
            party_read(&mut store, disk, scope.clone(), PARTY_ROOM)
        else {
            panic!("complete read for the turn's charge");
        };
        let tight = rows[0].owned_bytes().unwrap().checked_sub(1).unwrap();
        let result = party_read(&mut store, disk, scope, tight);
        let engine_store::Answer::Failed(engine_store::Failure::TurnProblem {
            why: reads::TurnFailure::TooLarge { bytes },
            ..
        }) = result
        else {
            panic!("oversize evidence: {result:?}")
        };
        assert_eq!(bytes, u64::try_from(KEPT).unwrap());
        // First the encoded page room, then the decoded resume limit, each on its own.
        let decoded = crate::WindowPage { row_bytes: NARROW, bytes: WIDE, turn_overhead: 0 };
        for (room, limits) in [(u64::from(NARROW), None), (ROOM, Some(decoded))] {
            let (_, next, cut) = page(ask(&mut store, disk, transcript(window(limits), 2, room)));
            assert!(next.is_some());
            assert_eq!(cut, None);
            let read = TranscriptRead::Window { task: LIVE, attempt: 1, turn: 1, after: next, limits };
            let (turns, next, cut) = page(ask(&mut store, disk, transcript(read, 2, room)));
            assert_eq!(turns.as_ref(), core::slice::from_ref(&kept));
            assert_eq!((next, cut), (None, Some(u32::try_from(KEPT).unwrap())));
        }
    }
}

#[test]
fn lowering_the_write_bound_refuses_new_oversized_turns() {
    let payload = [b'x'; KEPT];
    for file in [true, false] {
        let (store, _) = party_scene(file, &payload);
        let mut store = reopen_narrower(store);
        let mut above = Queue::uncapped();
        let mut below = fixtures::below();
        for (number, payload) in [(3, &[b'x'; FITS][..]), (4, payload.as_slice())] {
            let turn = fixtures::turn(LIVE, 1, u32::try_from(number).unwrap(), payload);
            let writes =
                Box::new([fixtures::header(number), fixtures::save(Record::Core(CoreRecord::Turn(turn.clone())))]);
            crate::down(&mut store, &fixtures::env(), fixtures::commit(number, writes), &mut above, &mut below);
            if number == 3 && file {
                assert!(above.is_empty());
                fixtures::written(&mut store, below, &[turn]);
                assert_eq!(store.stores.store.last(), number);
                below = fixtures::below();
            } else if number == 3 {
                let Some(Event::Committed { number: 3, .. }) = above.pop() else { panic!("bounded log turn commits") };
            } else {
                let event = above.pop();
                let Some(Event::Failed { number: 4, why: crate::CommitFailure::Check(crate::CommitCheck::Encoding) }) =
                    event
                else {
                    panic!("turn above the installed write bound: {event:?}");
                };
                assert_eq!(store.stores.store.last(), 3);
            }
            assert!(above.is_empty());
            assert!(below.transcripts.is_empty() && below.store.is_empty());
        }
    }
}

#[test]
fn log_window_reads_a_record_alone_when_the_page_has_no_room() {
    let mut store = opened();
    let turns = [fixtures::window_turn(LIVE, 2, 1, b"one"), fixtures::turn(LIVE, 2, 2, &[b'x'; 1024])];
    submit(&mut store, &turns);
    let first = length(&store, &turns[0]);
    let read = |after| TranscriptRead::Window { task: LIVE, attempt: 2, turn: 1, after, limits: None };
    let (got, next, cut) = page(ask(&mut store, None, transcript(read(None), 2, 67)));
    assert_eq!(got.as_ref(), &turns[..1]);
    assert_eq!(next, Some(first));
    assert_eq!(cut, None);
    let (got, next, cut) = page(ask(&mut store, None, transcript(read(next), 2, 67)));
    let mut expected = turns[1].clone();
    expected.transcript = Box::new([]);
    assert_eq!(got.as_ref(), &[expected]);
    assert_eq!(next, None);
    assert_eq!(cut, Some(1024));
}

#[test]
fn a_log_frame_past_the_page_bound_refuses_the_whole_commit() {
    let mut store = opened();
    let turn = fixtures::turn(LIVE, 1, 1, b"one");
    let bytes = u32::try_from(length(&store, &turn)).unwrap();
    store.limits.store.page.bytes = bytes.checked_sub(1).unwrap();
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(2, Box::new([fixtures::header(2), Write::Save(Record::Core(CoreRecord::Turn(turn)))])),
        &mut above,
        &mut below,
    );
    let Some(Event::FrameTooLarge { number: 2, task: LIVE, bytes: got, limit }) = above.pop() else {
        panic!("named frame refusal")
    };
    assert_eq!((got, limit), (bytes, bytes.checked_sub(1).unwrap()));
    assert!(above.is_empty() && below.store.is_empty() && below.transcripts.is_empty());
    assert_eq!(store.stores.store.last(), 1);
}

#[test]
fn dropping_a_turns_log_erases_its_place_and_sweeps_orphans_after_reopen() {
    let mut store = opened();
    submit(&mut store, &turns());
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(3, Box::new([fixtures::header(3), Write::DropTranscript { task: LIVE }])),
        &mut above,
        &mut below,
    );
    assert!(above.is_empty());
    fixtures::script(
        &mut store,
        below,
        &[
            fixtures::Answer::Opened { len: 0 },
            fixtures::Answer::Removed,
            fixtures::Answer::Synced,
            fixtures::Answer::Closed,
        ],
    );
    assert_eq!(store.stores.store.log_end(logs::turns(LIVE).unwrap()), 0);
    assert_eq!(own(&mut store, keys::Own::TurnLog { task: LIVE }), None);
    assert!(own(&mut store, keys::Own::LogAttempt { task: LIVE, attempt: 1 }).is_some());
    let events = ask(
        &mut store,
        None,
        transcript(TranscriptRead::Window { task: LIVE, attempt: 2, turn: 1, after: None, limits: None }, 1, 4096),
    );
    let [Event::Unread { .. }] = events.as_ref() else { panic!("dropped log is unread") };
    let mut store = fixtures::reopen(store);
    fixtures::run(
        &mut store,
        Request::Open {
            purpose: crate::Purpose::Serve,
            owner: OWNER,
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    submit(&mut store, &[]);
    assert_eq!(own(&mut store, keys::Own::LogAttempt { task: LIVE, attempt: 1 }), None);
    assert!(own(&mut store, keys::Own::LogAttempt { task: LIVE, attempt: 2 }).is_some());
    submit(&mut store, &[]);
    assert_eq!(own(&mut store, keys::Own::LogAttempt { task: LIVE, attempt: 2 }), None);
}

#[test]
fn a_record_skein_cannot_read_is_an_unread_frame() {
    use super::fixtures::disk::Disk;
    use skein_io::file;
    let mut disk = Disk::new(&[]);
    let mut store = disk.store();
    disk.open(&mut store);
    let turn = fixtures::window_turn(LIVE, 1, 1, b"one");
    let events = disk.request(
        &mut store,
        fixtures::commit(1, Box::new([fixtures::header(1), fixtures::save(Record::Core(CoreRecord::Turn(turn)))])),
    );
    let [Event::Committed { number: 1, .. }] = events.as_ref() else { panic!("durable turn: {events:?}") };
    let mut log_path = None;
    for (path, _, _) in disk.tree() {
        if path.ends_with(b"/logs/0000000000000000/000000000000002b") {
            log_path = Some(path);
        }
    }
    let path = log_path.expect("turns log");
    let root = disk.root().fd;
    let arrived = disk.file(0, file::Request::OpenWriteNoFollow { owner: OWNER, root, name: path });
    let file::Event::Opened { file, .. } = arrived.event else { panic!("open log to corrupt it") };
    disk.file(0, file::Request::WriteAt { owner: OWNER, file, offset: 4, bytes: Box::new([2]) });
    disk.file(0, file::Request::Sync { owner: OWNER, file });
    for read in [
        TranscriptRead::Window { task: LIVE, attempt: 1, turn: 1, after: None, limits: None },
        TranscriptRead::Turn { task: LIVE, attempt: 1, turn: 1 },
        TranscriptRead::Page { task: LIVE, backwards: true, after: None },
    ] {
        let events = disk.request(&mut store, transcript(read, 2, 4096));
        let [Event::Unread { owner: OWNER }] = events.as_ref() else { panic!("unread log frame: {events:?}") };
    }
}

fn many_turns_decoded_once(mut read: TranscriptRead, rows: u32) {
    use super::fixtures::disk::{Disk, Seen};
    const TURNS: u32 = 32;
    let mut disk = Disk::new(&[]);
    let mut limits = fixtures::store_limits();
    limits.store.page.rows = TURNS;
    let mut store = disk.store_with_limits(&limits);
    disk.open(&mut store);
    let mut expected = List::with_capacity(TURNS);
    for number in 1..=TURNS {
        let turn = if number == 1 {
            fixtures::window_turn(LIVE, 1, number, &[b'x'; 1024])
        } else {
            fixtures::turn(LIVE, 1, number, &[b'x'; 1024])
        };
        let events = disk.request(
            &mut store,
            fixtures::commit(
                u64::from(number),
                Box::new([
                    fixtures::header(u64::from(number)),
                    fixtures::save(Record::Core(CoreRecord::Turn(turn.clone()))),
                ]),
            ),
        );
        let [Event::Committed { .. }] = events.as_ref() else { panic!("durable turn: {events:?}") };
        expected.push(turn).unwrap();
    }
    let before = disk.requests().len();
    let expected = expected.into_boxed();
    let mut kept = 0;
    for _ in 0..TURNS {
        let (got, next, cut) =
            page(disk.request(&mut store, transcript(read, rows, u64::from(limits.store.page.bytes))));
        assert_eq!(cut, None);
        assert!(!got.is_empty());
        let start = if let TranscriptRead::Page { backwards: true, .. } = read {
            expected.len().checked_sub(kept).unwrap().checked_sub(got.len()).unwrap()
        } else {
            kept
        };
        assert_eq!(got.as_ref(), expected.get(start..start.checked_add(got.len()).unwrap()).unwrap());
        kept = kept.checked_add(got.len()).unwrap();
        if next.is_none() {
            break;
        }
        match &mut read {
            TranscriptRead::Page { after, .. } | TranscriptRead::Window { after, .. } => *after = next,
            TranscriptRead::Turn { .. } => unreachable!("page or window"),
        }
    }
    assert_eq!(kept, usize::try_from(TURNS).unwrap());
    // Calm payload I/O reads a four-byte length, then one whole frame for
    // each call to skein-kv's Read::accept (and its CRC/inflate decode).
    let mut decoded = 0_usize;
    for (driver, seen) in disk.requests().get(before..).unwrap() {
        if *driver == 0
            && let Seen::Read { max } = seen
            && *max > 4
        {
            decoded = decoded.checked_add(1).unwrap();
        }
    }
    assert_eq!(decoded, usize::try_from(TURNS).unwrap(), "whole frames decoded by skein-kv");
}

#[test]
fn forward_turns_log_decodes_each_record_once() {
    many_turns_decoded_once(TranscriptRead::Page { task: LIVE, backwards: false, after: None }, 32);
}

#[test]
fn backward_turns_log_decodes_each_record_once() {
    many_turns_decoded_once(TranscriptRead::Page { task: LIVE, backwards: true, after: None }, 32);
}

#[test]
fn resume_window_decodes_each_record_once() {
    many_turns_decoded_once(TranscriptRead::Window { task: LIVE, attempt: 1, turn: 1, after: None, limits: None }, 32);
}

#[test]
fn two_row_turns_pages_decode_each_record_once_in_both_directions() {
    for backwards in [false, true] {
        many_turns_decoded_once(TranscriptRead::Page { task: LIVE, backwards, after: None }, 2);
    }
}

#[test]
fn log_places_include_turns_queued_behind_a_files_sync() {
    const NEW: u64 = 24;
    let (mut store, _) = fixtures::opened_with_transcripts();
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(
            2,
            Box::new([
                fixtures::header(2),
                Write::Save(Record::Core(CoreRecord::Turn(fixtures::turn(LIVE, 1, 1, b"stored")))),
            ]),
        ),
        &mut above,
        &mut below,
    );
    let turns = [fixtures::window_turn(NEW, 1, 1, b"one"), fixtures::window_turn(NEW, 2, 1, b"two")];
    let (first, second) = (length(&store, &turns[0]), length(&store, &turns[1]));
    for (number, turn) in [(3, &turns[0]), (4, &turns[1])] {
        let events = fixtures::run(
            &mut store,
            fixtures::commit(
                number,
                Box::new([fixtures::header(number), Write::Save(Record::Core(CoreRecord::Turn(turn.clone())))]),
            ),
        );
        assert!(events.is_empty());
    }
    fixtures::script(
        &mut store,
        below,
        &[fixtures::Answer::Opened { len: 0 }, fixtures::Answer::Written, fixtures::Answer::Synced],
    );
    assert_eq!(store.stores.store.log_end(logs::turns(NEW).unwrap()), first.checked_add(second).unwrap());
    let row = own(&mut store, keys::Own::TurnLog { task: NEW }).unwrap();
    assert_eq!(codec::component::TurnLog::decode(&row).unwrap().window, Some(first));
    let row = own(&mut store, keys::Own::LogAttempt { task: NEW, attempt: 2 }).unwrap();
    assert_eq!(codec::component::LogAttempt::decode(&row).unwrap().first, first);
    let (got, next, _) = page(ask(
        &mut store,
        None,
        transcript(TranscriptRead::Page { task: NEW, backwards: false, after: None }, 2, 4096),
    ));
    assert_eq!(got.as_ref(), &turns);
    assert_eq!(next, None);
}

#[test]
fn a_commit_refusal_with_the_private_log_token_is_not_lost() {
    let mut store = opened();
    let mut events = Queue::uncapped();
    let owner = crate::transcripts::read::LOG_OWNER;
    events.push(skein_kv::Event::Refused { owner, refusal: skein_kv::Refusal::Busy });
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::directory::events_up(&mut store, false, &mut events, &mut above, &mut below);
    let Some(Event::Failed { number, why: crate::CommitFailure::Refused(skein_kv::Refusal::Busy) }) = above.pop()
    else {
        panic!("a commit number can equal the read's private token");
    };
    assert_eq!(number, owner.raw());
    assert!(above.is_empty());
    assert_eq!(store.phase, crate::Phase::Stopped);
}
