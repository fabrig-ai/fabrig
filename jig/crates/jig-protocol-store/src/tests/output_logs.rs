//! Output logs and their places have different retention horizons (protocol/store/output.md, 5).
use super::fixtures::{self, Answer, LIVE};
use super::history_logs::raw_commit;
use crate::{Event, Request, Store, Write, codec::component::HistoryLog, keys, logs};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{CoreRecord, Record};
use skein_kv::Op;
use skein_lib::{Queue, Token};

const LOG: u64 = (1 << 63) + LIVE;
const TURNS: u64 = LIVE * 2 + 1;
const PROCESSES: [(u64, u32); 3] = [(1, 1), (1, 2), (2, 1)];

fn place_key(attempt: u64, process: u32) -> Box<[u8]> {
    keys::encode_own(&keys::Own::OutputPlace { task: LIVE, attempt, process }, fixtures::KEY_LIMIT).unwrap()
}

fn opened() -> Store {
    let mut store = fixtures::opened();
    fixtures::committed(&mut store, Box::new([fixtures::header(1)]));
    store
}

fn seeded() -> Store {
    let mut store = opened();
    let turn = fixtures::window_turn(LIVE, 1, 1, b"turn");
    fixtures::committed(&mut store, Box::new([fixtures::header(2), Write::Save(Record::Core(CoreRecord::Turn(turn)))]));
    // There is no output writer or place value yet. Only the extent and keys matter.
    let frame = store.stores.store.frame(b"output").unwrap();
    let [first, second, third] =
        PROCESSES.map(|(attempt, process)| Op::Put { key: place_key(attempt, process), value: Box::new([0]) });
    raw_commit(
        &mut store,
        Box::new([
            Op::Append { log: LOG, frame },
            Op::Put {
                key: keys::encode_own(&keys::Own::History { task: LIVE }, fixtures::KEY_LIMIT).unwrap(),
                value: HistoryLog { record: None }.encode().unwrap(),
            },
            first,
            second,
            third,
        ]),
    );
    store
}

fn drop_transcript(store: &mut Store, number: u64, expect_log_drop: bool) {
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(
        store,
        &fixtures::env(),
        fixtures::commit(number, Box::new([fixtures::header(number), Write::DropTranscript { task: LIVE }])),
        &mut above,
        &mut below,
    );
    assert!(above.is_empty());
    if expect_log_drop {
        let pending = store.transcripts.current.as_ref().unwrap();
        assert!(pending.ops.contains(&Op::Drop { log: LOG }));
    }
    let events =
        fixtures::script(store, below, &[Answer::Opened { len: 0 }, Answer::NotFound, Answer::Synced, Answer::Closed]);
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("drop did not commit: {events:?}") };
    assert_eq!(*found, number);
}

fn places_left(store: &mut Store) -> [bool; 3] {
    PROCESSES.map(|(attempt, process)| fixtures::get_kv(store, &place_key(attempt, process)).is_some())
}

fn reopen(store: Store, number: u64) -> Store {
    let mut store = fixtures::reopen(store);
    let events = fixtures::run(
        &mut store,
        Request::Open {
            purpose: crate::Purpose::Serve,
            owner: Token::new(1),
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    let [Event::Opened { last, .. }, Event::Census { .. }] = events.as_ref() else {
        panic!("reopen failed: {events:?}")
    };
    assert_eq!(*last, number);
    store
}

#[test]
fn dropping_transcripts_drops_the_output_log_but_keeps_process_places() {
    let mut store = seeded();
    drop_transcript(&mut store, 4, true);
    for log in [TURNS, LOG] {
        assert_eq!(fixtures::get_kv(&mut store, &logs::extent_key(log)), None);
        assert_eq!(store.stores.store.log_end(log), 0);
    }
    assert_eq!(places_left(&mut store), [true; 3]);
    fixtures::committed(&mut store, Box::new([fixtures::header(5)]));
    assert_eq!(places_left(&mut store), [true; 3]);
    let mut store = reopen(store, 5);
    fixtures::committed(&mut store, Box::new([fixtures::header(6)]));
    assert_eq!(places_left(&mut store), [true; 3]);
}

#[test]
fn dropping_history_sweeps_output_places_one_per_commit_across_reopen() {
    let mut store = seeded();
    drop_transcript(&mut store, 4, true);
    fixtures::committed(&mut store, Box::new([fixtures::header(5), Write::DropHistory { task: LIVE }]));
    assert_eq!(places_left(&mut store), [true; 3]);
    fixtures::committed(&mut store, Box::new([fixtures::header(6)]));
    assert_eq!(places_left(&mut store), [false, true, true]);
    let mut store = reopen(store, 6);
    fixtures::committed(&mut store, Box::new([fixtures::header(7)]));
    assert_eq!(places_left(&mut store), [false, false, true]);
    fixtures::committed(&mut store, Box::new([fixtures::header(8)]));
    assert_eq!(places_left(&mut store), [false; 3]);
}

#[test]
fn dropping_a_transcript_without_output_commits_harmlessly() {
    let mut store = opened();
    drop_transcript(&mut store, 2, false);
}
