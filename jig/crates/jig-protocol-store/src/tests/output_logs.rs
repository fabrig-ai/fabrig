//! Atomic output appends, read pages and retention (jig/docs/design/protocol/store/output.md, 8).
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "focused steps inspect owned test terminals and operation lists"
)]
use super::fixtures::{self, Answer, LIVE, disk::Disk};
use super::history_logs::raw_commit;
use crate::codec::component::OutputPlace;
use crate::{
    CommitCheck, CommitFailure, Event, OutputAnswer, OutputProcess, OutputRead, Request, Store, Write, keys, logs,
};
use alloc::{boxed::Box, vec::Vec};
use jig_domain_core_vocabulary::{
    CoreRecord, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRecord,
    OutputRun, Record,
};
use skein_kv::Op;
use skein_lib::{List, Queue, Token, Wall};

const LOG: u64 = (1 << 63) + LIVE;
const TURNS: u64 = LIVE * 2 + 1;
const PROCESSES: [(u64, u32); 3] = [(1, 1), (1, 2), (2, 1)];
const OWNER: Token = Token::new(73);
const STARTED: u64 = 30;
const GAP: u64 = 1000;
const HEAD: &[u8] = b"hello world";
const TURN: [u8; 2] = smith_transcript::v8::VERSION.to_be_bytes();
const TAIL: &[u8] = b"done";
const LENGTH: u64 = 11 + GAP + 4;
const SETS: crate::OwnerSets = crate::OwnerSets { sets: &[crate::SKEIN_SET, crate::SMITH_SET, crate::JIG_STORE_SET] };

fn place_key(attempt: u64, process: u32) -> Box<[u8]> {
    keys::encode_own(&keys::Own::OutputPlace { task: LIVE, attempt, process }, fixtures::KEY_LIMIT).unwrap()
}

fn place(store: &mut Store, attempt: u64, process: u32) -> OutputPlace {
    OutputPlace::decode(&fixtures::get_kv(store, &place_key(attempt, process)).expect("kept output place")).unwrap()
}

fn open(store: &mut Store, number: u64) {
    store.owner_sets(SETS);
    let events = fixtures::run(
        store,
        Request::Open {
            purpose: crate::Purpose::Serve,
            owner: Token::new(1),
            root: fixtures::ROOT,
            installation: fixtures::INSTALLATION,
        },
    );
    let [Event::Opened { last, .. }, Event::Census { .. }] = events.as_ref() else { panic!("open failed: {events:?}") };
    assert_eq!(*last, number);
}

fn ready() -> Store {
    let mut limits = fixtures::registered_store_limits();
    limits.commits.writes = 8;
    limits.store.page.rows = 8;
    let checked = crate::check(&limits).unwrap();
    let stores = crate::Stores {
        store: skein_kv::Store::memory(&limits.store),
        secrets: skein_kv::Store::memory(&limits.secrets),
    };
    let mut store = Store::over(&checked, fixtures::APPLICATION, &[], stores);
    open(&mut store, 0);
    store
}

fn opened() -> Store {
    let mut store = ready();
    fixtures::committed(&mut store, Box::new([fixtures::header(1), attempt()]));
    store
}

fn attempt() -> Write {
    Write::Save(Record::Tasks(jig_domain_tasks::Stored::Attempt(jig_domain_tasks::AttemptRow {
        task: LIVE,
        attempt: 1,
        claimed: None,
        started: None,
        ended: None,
        end: None,
        phases: None,
        sources: None,
    })))
}

fn record(process: u32, at: u64, part: OutputPart) -> OutputRecord {
    OutputRecord { attempt: 1, process, at, part }
}

fn begin(attempt: u64, process: u32, label: &[u8]) -> OutputRecord {
    OutputRecord {
        attempt,
        process,
        at: 0,
        part: OutputPart::Begin(OutputBegin { label: label.into(), started: Wall::from_nanos(STARTED * 1_000_000) }),
    }
}

fn chunk(at: u64, bytes: &[u8], runs: &[u32]) -> OutputRecord {
    let runs = runs
        .iter()
        .enumerate()
        .map(|(index, length)| OutputRun {
            pipe: if index % 2 == 0 { OutputPipe::Stdout } else { OutputPipe::Stderr },
            length: *length,
        })
        .collect();
    record(1, at, OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs }))
}

fn gap(at: u64, bytes: u64) -> OutputRecord {
    record(1, at, OutputPart::Gap(OutputGap { bytes }))
}

fn ending(read: u64, dropped: u64) -> OutputEnd {
    OutputEnd { ending: OutputEnding::Exited { code: 23 }, ended: Wall::from_nanos(55_000_000), read, dropped }
}

fn end(at: u64, dropped: u64) -> OutputRecord {
    record(1, at, OutputPart::End(ending(at, dropped)))
}

fn write(record: OutputRecord) -> Write {
    Write::Output { task: LIVE, record }
}

fn frame_bytes(store: &Store, record: &OutputRecord) -> u64 {
    let bytes = crate::output::stored(store, record).unwrap();
    store.stores.store.frame(&bytes).unwrap().len()
}

fn first_records() -> [OutputRecord; 5] {
    [begin(1, 1, b"pre"), chunk(0, HEAD, &[5, 6]), begin(1, 2, b"main"), gap(11, GAP), chunk(11 + GAP, TAIL, &[4])]
}

fn page(task: u64, attempt: u64, process: u32, backwards: bool, after: Option<u64>) -> OutputRead {
    OutputRead::Page { task, attempt, process, backwards, after }
}

fn ask(read: OutputRead, rows: u32, bytes: u64) -> Request {
    Request::Output { owner: OWNER, read, rows, bytes }
}

fn answer(events: Box<[Event]>) -> OutputAnswer {
    let Ok([Event::Output { owner: OWNER, answer }]) = <Box<[Event; 1]>>::try_from(events).map(|events| *events) else {
        panic!("one output answer for the request's owner")
    };
    answer
}

fn committed(events: &[Event], expected: u64) {
    let [Event::Committed { number, .. }] = events else { panic!("durable commit: {events:?}") };
    assert_eq!(*number, expected);
}

struct RecordPage {
    records: Box<[OutputRecord]>,
    next: Option<u64>,
    span: (u64, u64),
    process: OutputProcess,
}

fn records(answer: OutputAnswer) -> RecordPage {
    let OutputAnswer::Records { records, next, span, process } = answer else { panic!("output records: {answer:?}") };
    RecordPage { records, next, span, process }
}

fn processes(answer: OutputAnswer) -> (Box<[OutputProcess]>, Option<(u64, u32)>, bool) {
    let OutputAnswer::Processes { processes, next, gone } = answer else { panic!("output processes: {answer:?}") };
    (processes, next, gone)
}

fn read(store: &mut Store, read: OutputRead, rows: u32, bytes: u64) -> OutputAnswer {
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(store, &fixtures::env(), ask(read, rows, bytes), &mut above, &mut below);
    assert!(below.store.is_empty() && below.transcripts.is_empty());
    answer(fixtures::events(&mut above))
}

fn list(store: &mut Store, after: Option<(u64, u32)>, rows: u32) -> (Box<[OutputProcess]>, Option<(u64, u32)>, bool) {
    processes(read(store, OutputRead::Processes { task: LIVE, after }, rows, 0))
}

#[test]
fn appends_keep_order_and_put_each_place_once() {
    let mut store = opened();
    fixtures::committed_with_places(&mut store, Box::new([fixtures::header(2)]), &[LIVE]);
    let expected = first_records();
    let sizes = expected.each_ref().map(|record| frame_bytes(&store, record));
    let log_end = sizes.iter().sum();
    let mut writes = List::with_capacity(8);
    writes.push(fixtures::header(3)).unwrap();
    writes.push(Write::Save(Record::Core(CoreRecord::Turn(fixtures::turn(LIVE, 1, 1, &TURN))))).unwrap();
    for record in expected.clone() {
        writes.push(write(record)).unwrap();
    }
    let mut below = fixtures::below();
    let mut above = Queue::uncapped();
    crate::down(&mut store, &fixtures::env(), fixtures::commit(3, writes.into_boxed()), &mut above, &mut below);
    assert!(above.is_empty(), "file sync still pending: {above:?}");
    let pending = store.transcripts.current.as_ref().expect("waiting on file sync");
    let appends: Vec<_> = pending
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Append { log: LOG, frame } => Some(frame.len()),
            Op::Append { .. } | Op::Put { .. } | Op::Erase { .. } | Op::Drop { .. } => None,
        })
        .collect();
    assert_eq!(appends, sizes);
    for process in [1, 2] {
        let key = place_key(1, process);
        assert_eq!(
            pending
                .ops
                .iter()
                .filter(|op| match op {
                    Op::Put { key: found, .. } => found == &key,
                    Op::Erase { .. } | Op::Append { .. } | Op::Drop { .. } => false,
                })
                .count(),
            1
        );
    }
    let events = fixtures::script(&mut store, below, &[Answer::Opened { len: 0 }, Answer::Written, Answer::Synced]);
    committed(&events, 3);
    assert_eq!(store.stores.store.log_end(LOG), log_end);
    assert_eq!(
        place(&mut store, 1, 1),
        OutputPlace {
            first: 0,
            end: log_end,
            length: LENGTH,
            gaps: GAP,
            label: b"pre".as_slice().into(),
            started: STARTED,
            ended: None,
        }
    );
    let other = place(&mut store, 1, 2);
    assert_eq!((other.first, other.end), (sizes[0] + sizes[1], sizes[0] + sizes[1] + sizes[2]));
    let RecordPage { records: found, next, .. } = records(read(&mut store, page(LIVE, 1, 1, false, None), 8, 4096));
    assert_eq!(found.as_ref(), &[expected[0].clone(), expected[1].clone(), expected[3].clone(), expected[4].clone()]);
    assert_eq!(next, None);
    let last = end(LENGTH, GAP);
    let last_size = frame_bytes(&store, &last);
    fixtures::committed(&mut store, Box::new([fixtures::header(4), write(last)]));
    let ended = place(&mut store, 1, 1);
    assert_eq!(ended.end, log_end + last_size);
    assert_eq!(ended.ended, Some(ending(LENGTH, GAP)));
}

#[test]
fn output_places_include_records_queued_behind_a_files_sync() {
    let mut store = opened();
    fixtures::committed_with_places(&mut store, Box::new([fixtures::header(2)]), &[LIVE]);
    let mut below = fixtures::below();
    let mut above = Queue::uncapped();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(
            3,
            Box::new([
                fixtures::header(3),
                Write::Save(Record::Core(CoreRecord::Turn(fixtures::turn(LIVE, 1, 1, &TURN)))),
            ]),
        ),
        &mut above,
        &mut below,
    );
    assert!(above.is_empty());
    let [first, second] = [begin(1, 1, b"one"), chunk(0, HEAD, &[11])];
    let extent = frame_bytes(&store, &first) + frame_bytes(&store, &second);
    for (number, record) in [(4, first.clone()), (5, second.clone())] {
        assert!(
            fixtures::run(&mut store, fixtures::commit(number, Box::new([fixtures::header(number), write(record)])))
                .is_empty()
        );
    }
    assert_eq!(store.stores.store.last(), 2);
    assert!(list(&mut store, None, 2).0.is_empty());
    let events = fixtures::script(&mut store, below, &[Answer::Opened { len: 0 }, Answer::Written, Answer::Synced]);
    assert_eq!(events.len(), 3);
    for (event, number) in events.iter().zip([3, 4, 5]) {
        committed(core::slice::from_ref(event), number);
    }
    let place = place(&mut store, 1, 1);
    assert_eq!((place.first, place.end, place.length), (0, extent, 11));
    let RecordPage { records: found, next, .. } = records(read(&mut store, page(LIVE, 1, 1, false, None), 2, 4096));
    assert_eq!(found.as_ref(), &[first, second]);
    assert_eq!(next, None);
}

fn refused(store: &mut Store, writes: Box<[Write]>, check: CommitCheck) {
    let last = store.stores.store.last();
    let extent = fixtures::get_kv(store, &logs::extent_key(LOG));
    let row = fixtures::get_kv(store, &place_key(1, 1));
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    let expected = last.checked_add(1).unwrap();
    crate::down(store, &fixtures::env(), fixtures::commit(expected, writes), &mut above, &mut below);
    let events = fixtures::events(&mut above);
    let [Event::Failed { number, why: CommitFailure::Check(why) }] = events.as_ref() else {
        panic!("expected {check:?} without a commit: {events:?}")
    };
    assert_eq!(*number, expected);
    assert_eq!(*why, check);
    assert!(below.store.is_empty() && below.transcripts.is_empty());
    assert_eq!(store.stores.store.last(), last);
    assert_eq!(fixtures::get_kv(store, &logs::extent_key(LOG)), extent);
    assert_eq!(fixtures::get_kv(store, &place_key(1, 1)), row);
}

#[test]
fn malformed_output_fails_before_writing() {
    let first = begin(1, 1, b"one");
    let mut at_three = first.clone();
    at_three.at = 3;
    let begun = core::slice::from_ref(&first);
    let ended = &[first.clone(), end(0, 0)];
    let cases: [(&[OutputRecord], _); 11] = [
        (begun, first.clone()),
        (&[], at_three),
        (&[], chunk(0, HEAD, &[11])),
        (begun, chunk(1, HEAD, &[11])),
        (ended, chunk(0, HEAD, &[11])),
        (ended, gap(0, GAP)),
        (ended, end(0, 0)),
        (begun, chunk(0, &[], &[])),
        (begun, chunk(0, HEAD, &[11, 0])),
        (begun, chunk(0, HEAD, &[10])),
        (begun, gap(0, 0)),
    ];
    // Use the same durable prefix in each scene; the good write in the bad commit must not land either.
    let next = begin(1, 2, b"not kept");
    for (prefix, bad) in cases {
        let mut store = opened();
        if !prefix.is_empty() {
            let writes = prefix.iter().cloned().map(write).collect();
            fixtures::committed(&mut store, writes);
        }
        refused(&mut store, Box::new([write(next.clone()), write(bad)]), CommitCheck::Output);
        assert_eq!(fixtures::get_kv(&mut store, &place_key(1, 2)), None);
    }
}

#[test]
fn output_log_capacity_and_switching_refuse_without_writing() {
    let first = begin(1, 1, b"one");
    let mut store = opened();
    refused(&mut store, Box::new([Write::Output { task: 1 << 62_u32, record: first.clone() }]), CommitCheck::Capacity);
    for drop_first in [false, true] {
        let mut store = opened();
        let mut writes = [write(first.clone()), Write::DropTranscript { task: LIVE }];
        if drop_first {
            writes.swap(0, 1);
        }
        refused(&mut store, Box::new(writes), CommitCheck::Capacity);
    }
    let mut store = opened();
    let levels = crate::codec::component::Levels { skein: None, smith: None, jig: None, application: None };
    store.directory.opening = crate::directory::Opening::Pending(Box::new(crate::upgrade::switch::Pending {
        before: levels,
        after: levels,
        counts: List::uncapped(),
        introduced: List::uncapped(),
        stage: crate::upgrade::switch::Stage::Pending,
    }));
    refused(&mut store, Box::new([write(first)]), CommitCheck::Switching);
}

#[test]
fn process_lists_use_only_sorted_durable_places() {
    let mut disk = Disk::new(&[]);
    let mut store = super::dev_store::first_frame_commit(&mut disk);
    let events = disk.request(&mut store, fixtures::commit(2, Box::new([attempt()])));
    committed(&events, 2);
    let writes = [begin(2, 1, b"again"), begin(1, 2, b"two"), begin(1, 1, b"one"), gap(0, GAP)].map(write);
    let events = disk.request(&mut store, fixtures::commit(3, Box::new(writes)));
    committed(&events, 3);
    let events = disk.request(&mut store, fixtures::commit(4, Box::new([write(end(GAP, GAP))])));
    committed(&events, 4);
    let (first, next, gone) = list(&mut store, None, 2);
    let open = |attempt, process, label: &str| OutputProcess {
        attempt,
        process,
        label: label.into(),
        started: STARTED,
        length: 0,
        gaps: 0,
        end: None,
    };
    let ended = OutputProcess { length: GAP, gaps: GAP, end: Some(ending(GAP, GAP)), ..open(1, 1, "one") };
    assert_eq!(first.as_ref(), &[ended, open(1, 2, "two")]);
    assert_eq!(next, Some((1, 2)));
    assert!(!gone);
    let (last, next, gone) = list(&mut store, next, 2);
    assert_eq!(last.as_ref(), &[open(2, 1, "again")]);
    assert_eq!(next, None);
    assert!(!gone);
    let (none, next, gone) = processes(read(&mut store, OutputRead::Processes { task: LIVE + 1, after: None }, 2, 0));
    assert!(none.is_empty() && next.is_none() && !gone);
}

#[test]
fn output_pages_continue_in_both_directions_and_charge_other_processes() {
    let mut store = opened();
    let expected = first_records();
    let sizes = expected.each_ref().map(|record| frame_bytes(&store, record));
    fixtures::committed(&mut store, Box::new(expected.clone().map(write)));
    let [first, head, other, gap, tail] = expected;
    let before_other = sizes[0] + sizes[1];
    let after_other = before_other + sizes[2];
    // The following wanted record would fit without the intervening begin.
    let budget = after_other + sizes[3] - 1;
    let end = sizes.iter().sum::<u64>();
    let process = OutputProcess {
        attempt: 1,
        process: 1,
        label: "pre".into(),
        started: STARTED,
        length: LENGTH,
        gaps: GAP,
        end: None,
    };
    let found = records(read(&mut store, page(LIVE, 1, 1, false, None), 4, budget));
    assert_eq!(found.records.as_ref(), &[first.clone(), head.clone()]);
    assert_eq!(found.next, Some(after_other));
    assert_eq!(found.span, (0, after_other), "the span includes the intervening begin");
    assert_eq!(found.process, process);
    let found = records(read(&mut store, page(LIVE, 1, 1, false, found.next), 2, 4096));
    assert_eq!(found.records.as_ref(), &[gap.clone(), tail.clone()]);
    assert_eq!(found.next, None);
    assert_eq!(found.span, (after_other, end));
    assert_eq!(found.process, process);
    let budget = sizes[4] + sizes[3] + sizes[2] + sizes[1] - 1;
    let found = records(read(&mut store, page(LIVE, 1, 1, true, None), 4, budget));
    assert_eq!(found.records.as_ref(), &[tail.clone(), gap]);
    assert_eq!(found.next, Some(before_other));
    assert_eq!(found.span, (before_other, end));
    assert_eq!(found.process, process);
    let found = records(read(&mut store, page(LIVE, 1, 1, true, found.next), 2, 4096));
    assert_eq!(found.records.as_ref(), &[head.clone(), first.clone()]);
    assert_eq!(found.next, None);
    assert_eq!(found.span, (0, before_other));
    assert_eq!(found.process, process);
    for (backwards, first) in [(false, first), (true, tail)] {
        let found = records(read(&mut store, page(LIVE, 1, 1, backwards, None), 4, 1));
        assert_eq!(found.records.as_ref(), &[first]);
        assert!(found.next.is_some());
    }
    // A row-limited page can stop just before an interleaved record.
    let found = records(read(&mut store, page(LIVE, 1, 1, false, Some(sizes[0])), 1, 4096));
    assert_eq!(found.records.as_ref(), &[head]);
    assert_eq!(found.next, Some(before_other));
    let found = records(read(&mut store, page(LIVE, 1, 1, false, found.next), 1, 1));
    assert_eq!(found.records.first().unwrap().at, 11);
    assert!(found.next.is_some());
    assert_eq!(records(read(&mut store, page(LIVE, 1, 2, false, None), 4, 4096)).records.as_ref(), &[other]);
}

#[test]
fn a_running_output_page_spans_its_end_and_reads_on_after_an_append() {
    let mut store = opened();
    let begin = begin(1, 1, b"pre");
    let end = frame_bytes(&store, &begin);
    fixtures::committed(&mut store, Box::new([write(begin)]));
    let from_end = page(LIVE, 1, 1, false, Some(end));
    let empty = records(read(&mut store, from_end, 2, 4096));
    assert!(empty.records.is_empty());
    assert_eq!(empty.span, (end, end));
    assert_eq!(empty.next, None);
    assert_eq!(
        empty.process,
        OutputProcess { attempt: 1, process: 1, label: "pre".into(), started: STARTED, length: 0, gaps: 0, end: None }
    );
    let chunk = chunk(0, TAIL, &[4]);
    let after = end + frame_bytes(&store, &chunk);
    fixtures::committed(&mut store, Box::new([write(chunk.clone())]));
    let added = records(read(&mut store, from_end, 2, 4096));
    assert_eq!(added.records.as_ref(), &[chunk]);
    assert_eq!(added.span, (end, after));
    assert_eq!(added.next, None);
    assert_eq!(added.process, OutputProcess { length: 4, ..empty.process });
}

#[test]
fn output_pages_distinguish_gone_missing_and_unread() {
    use skein_io::file;
    let mut disk = Disk::new(&[]);
    let mut store = super::dev_store::first_frame_commit(&mut disk);
    let OutputAnswer::Gone = read(&mut store, page(LIVE, 1, 1, false, None), 1, 4096) else { panic!("no log") };
    let events = disk.request(&mut store, fixtures::commit(2, Box::new([attempt(), write(begin(1, 1, b"one"))])));
    committed(&events, 2);
    let OutputAnswer::Missing = read(&mut store, page(LIVE, 1, 2, false, None), 1, 4096) else {
        panic!("missing process")
    };
    let suffix = skein_kv::log_path(LOG);
    let name = disk.tree().into_iter().find(|(path, _, _)| path.ends_with(&suffix)).expect("output log").0;
    let root = disk.root().fd;
    let arrived = disk.file(0, file::Request::OpenWriteNoFollow { owner: OWNER, root, name });
    let file::Event::Opened { file, .. } = arrived.event else { panic!("open output log") };
    disk.file(0, file::Request::WriteAt { owner: OWNER, file, offset: 4, bytes: Box::new([2]) });
    disk.file(0, file::Request::Sync { owner: OWNER, file });
    let request = ask(page(LIVE, 1, 1, false, None), 1, 4096);
    let OutputAnswer::Unread = answer(disk.request(&mut store, request)) else { panic!("unreadable log") };
}

#[test]
fn output_pages_convert_a_kept_older_layout_without_writing() {
    let mut maps = fixtures::stores();
    maps.store.logs(skein_kv::LogRule { prefix: Box::from(logs::EXTENTS) });
    let mut store = super::output::open_with_layouts(maps);
    fixtures::committed(&mut store, Box::new([attempt()]));
    let label = b"pre-merge";
    let body = super::output::begin_body(6, &0_u32.to_be_bytes(), label);
    let frame = store.stores.store.frame(&body).unwrap();
    let place = OutputPlace {
        first: 0,
        end: frame.len(),
        length: 0,
        gaps: 0,
        label: label.as_slice().into(),
        started: 1_764_806_400_000,
        ended: None,
    };
    raw_commit(
        &mut store,
        Box::new([Op::Append { log: LOG, frame }, Op::Put { key: place_key(1, 2), value: place.encode().unwrap() }]),
    );
    let last = store.stores.store.last();
    let found = records(read(&mut store, page(LIVE, 1, 2, false, None), 1, 4096));
    assert_eq!(found.records.as_ref(), &[super::output::begin(0, label)]);
    assert_eq!(found.next, None);
    assert_eq!(store.stores.store.last(), last);
}

#[test]
fn an_output_read_holds_its_cut_ahead_of_the_next_commit() {
    let mut disk = Disk::new(&[]);
    let mut store = super::dev_store::first_frame_commit(&mut disk);
    let first = begin(1, 1, b"one");
    let events = disk.request(&mut store, fixtures::commit(2, Box::new([attempt(), write(first.clone())])));
    committed(&events, 2);
    let env = fixtures::env();
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(&mut store, &env, ask(page(LIVE, 1, 1, false, None), 4, 4096), &mut above, &mut below);
    assert!(above.is_empty() && !below.store.is_empty());
    let request = fixtures::commit(3, Box::new([fixtures::header(3), write(end(0, 0))]));
    crate::down(&mut store, &env, request, &mut above, &mut below);
    assert!(above.is_empty());
    assert_eq!(store.stores.store.last(), 2);
    assert_eq!(store.phase, crate::Phase::Ready { next: 3, format_due: false });
    disk.drive(&mut below, |io, below| crate::up(&mut store, &env, io, &mut above, below));
    let events = fixtures::events(&mut above);
    let [
        Event::Output { owner: OWNER, answer: OutputAnswer::Records { records, next: None, process, .. } },
        Event::Committed { number: 3, .. },
    ] = events.as_ref()
    else {
        panic!("read then commit: {events:?}")
    };
    assert_eq!(records.as_ref(), &[first]);
    assert_eq!(process.end, None, "a page does not include the later commit's place");
}

fn seeded() -> Store {
    let mut store = opened();
    let turn = fixtures::window_turn(LIVE, 1, 1, &TURN);
    fixtures::committed(&mut store, Box::new([fixtures::header(2), Write::Save(Record::Core(CoreRecord::Turn(turn)))]));
    let records = PROCESSES.map(|(attempt, process)| write(begin(attempt, process, b"process")));
    fixtures::committed(&mut store, Box::new(records));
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
    open(&mut store, number);
    store
}

fn gone_but_listed(store: &mut Store) {
    let OutputAnswer::Gone = read(store, page(LIVE, 1, 1, false, None), 1, 4096) else { panic!("log dropped") };
    let (places, next, gone) = list(store, None, 3);
    assert!(gone && next.is_none());
    let ids: Vec<_> = places.iter().map(|row| (row.attempt, row.process)).collect();
    assert_eq!(ids, PROCESSES);
}

#[test]
fn dropping_transcripts_drops_the_output_log_but_keeps_process_places() {
    let mut store = seeded();
    drop_transcript(&mut store, 4, true);
    for log in [TURNS, LOG] {
        assert_eq!(fixtures::get_kv(&mut store, &logs::extent_key(log)), None);
        assert_eq!(store.stores.store.log_end(log), 0);
    }
    gone_but_listed(&mut store);
    assert_eq!(places_left(&mut store), [true; 3]);
    fixtures::committed(&mut store, Box::new([fixtures::header(5)]));
    assert_eq!(places_left(&mut store), [true; 3]);
    let mut store = reopen(store, 5);
    fixtures::committed(&mut store, Box::new([fixtures::header(6)]));
    assert_eq!(places_left(&mut store), [true; 3]);
    gone_but_listed(&mut store);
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
    let (places, next, gone) = list(&mut store, None, 3);
    assert!(places.is_empty() && next.is_none() && !gone);
}

#[test]
fn dropping_a_transcript_without_output_commits_harmlessly() {
    let mut store = opened();
    drop_transcript(&mut store, 2, false);
}
