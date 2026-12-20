//! Delayed history reads and commit ordering at file-operation steps.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "ordinary Rust disk step tests inspect requests and complete answers"
)]
use super::*;
use crate::{Below, Io};
use fixtures::disk::Disk;
use jig_domain_core_vocabulary::engine::store as engine_store;
use skein_io::file;

fn setup() -> (Disk, Store) {
    let mut disk = Disk::new(&[]);
    let mut store = disk.store();
    let opened = disk.open(&mut store);
    let [Event::Opened { .. }, Event::Census { .. }] = opened.as_ref() else { panic!("opened: {opened:?}") };
    for (task, requester) in [(CHILD, tasks::Party::Task(GOAL)), (GOAL, tasks::Party::Person(ALICE))] {
        let number = store.stores.store.last().checked_add(1).unwrap();
        let events = disk.request(
            &mut store,
            fixtures::commit(
                number,
                Box::new([
                    fixtures::header(number),
                    fixtures::save(fixtures::ended_of(task, requester)),
                    fixtures::save(fixtures::terminal(task, 1)),
                    fixtures::save(fixtures::history(task, 1)),
                ]),
            ),
        );
        let [Event::Committed { .. }] = events.as_ref() else { panic!("committed: {events:?}") };
    }
    (disk, store)
}
fn begin(store: &mut Store, range: reads::Range) -> (Queue<Event>, Below) {
    let mut above = Queue::uncapped();
    let mut below = fixtures::below();
    crate::down(store, &fixtures::env(), Request::Read { owner: Token::new(7), range }, &mut above, &mut below);
    assert!(above.is_empty(), "a history fetch answers later");
    assert!(!below.store.is_empty());
    (above, below)
}
fn drive(disk: &mut Disk, store: &mut Store, above: &mut Queue<Event>, below: &mut Below) -> Vec<u64> {
    let mut starts = Vec::new();
    drive_store(disk, store, above, below, |request| {
        if let file::Request::ReadAt { offset, .. } = request {
            starts.push(*offset);
        }
    });
    starts
}
fn drive_store(
    disk: &mut Disk,
    store: &mut Store,
    above: &mut Queue<Event>,
    below: &mut Below,
    mut observe: impl FnMut(&file::Request),
) {
    for _ in 0_u32..256 {
        let Some(request) = below.store.pop() else { return };
        observe(&request);
        let arrived = disk.file(0, request);
        crate::up(store, &fixtures::env(), Io::Store(arrived), above, below);
    }
    panic!("bounded history fetch");
}
fn answer(events: Box<[Event]>) -> engine_store::Answer {
    let mut events = events.into_iter();
    let Some(Event::Read { result, .. }) = events.next() else { panic!("one read") };
    assert!(events.next().is_none());
    result
}
// The requester and both delegates fit alongside first-use logs; the scan exceeds the entire cache.
const OPEN_LOGS: u32 = 6;
const HOT_TASKS: [u64; 3] = [GOAL, CHILD, GRANDCHILD];
const SCAN_TASKS: [u64; 7] =
    [GRANDCHILD + 1, GRANDCHILD + 2, GRANDCHILD + 3, GRANDCHILD + 4, GRANDCHILD + 5, GRANDCHILD + 6, GRANDCHILD + 7];
const JOINED_FRAME_READS: usize = 2 * HOT_TASKS.len(); // a length and a frame per history

fn scan_scene() -> (Disk, Store) {
    let mut limits = fixtures::store_limits();
    limits.store.logs = OPEN_LOGS;
    let mut disk = Disk::new(&[]);
    let mut store = disk.store_with_limits(&limits);
    let opened = disk.open(&mut store);
    let [Event::Opened { .. }, Event::Census { .. }] = opened.as_ref() else { panic!("opened: {opened:?}") };
    for task in HOT_TASKS.into_iter().chain(SCAN_TASKS) {
        let requester =
            if task == CHILD || task == GRANDCHILD { tasks::Party::Task(GOAL) } else { tasks::Party::Person(ALICE) };
        let number = store.stores.store.last().checked_add(1).unwrap();
        let mut writes = Vec::from([fixtures::header(number), fixtures::save(fixtures::ended_of(task, requester))]);
        if task == CHILD || task == GRANDCHILD {
            writes.push(fixtures::save(fixtures::ended_delegate(GOAL, task)));
        }
        let events = disk.request(&mut store, fixtures::commit(number, writes.into_boxed_slice()));
        let [Event::Committed { .. }] = events.as_ref() else { panic!("committed: {events:?}") };
    }
    // No handles from the writes carry into any of the measured reads.
    disk.crash(1);
    let mut store = disk.store_with_limits(&limits);
    let opened = disk.open(&mut store);
    let [Event::Opened { .. }, Event::Census { .. }] = opened.as_ref() else { panic!("reopened: {opened:?}") };
    (disk, store)
}

fn payload_paths(tasks: &[u64]) -> Vec<Box<[u8]>> {
    tasks.iter().map(|&task| skein_kv::log_path(logs::history(task).unwrap())).collect()
}

struct ReadTrace {
    rows: Box<[reads::Row]>,
    next: Option<reads::Position>,
    opens: Vec<Box<[u8]>>,
    reads: usize,
}
fn observe_read(disk: &mut Disk, store: &mut Store, range: reads::Range) -> ReadTrace {
    let (mut above, mut below) = begin(store, range);
    let mut opens = Vec::new();
    let mut reads = 0_usize;
    drive_store(disk, store, &mut above, &mut below, |request| {
        if let file::Request::OpenWriteNoFollow { name, .. } = request {
            opens.push(name.clone());
        }
        if let file::Request::ReadAt { .. } = request {
            reads = reads.checked_add(1).expect("bounded file requests");
        }
    });
    opens.sort();
    let result = answer(fixtures::events(&mut above));
    let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) = result else {
        panic!("page: {result:?}")
    };
    ReadTrace { rows, next, opens, reads }
}

#[test]
fn repeated_ended_delegate_view_keeps_its_logs_through_a_scan() {
    let (mut disk, mut store) = scan_scene();
    let mut hot = fixtures::read(ALICE, reads::Scope::EndedDelegates { task: GOAL });
    hot.rows = 1; // Stop before the second delegate so this page has a continuation.
    let cold = observe_read(&mut disk, &mut store, hot.clone());
    assert_eq!(cold.opens, payload_paths(&HOT_TASKS), "cold view opens each joined log once");
    assert_eq!(cold.reads, JOINED_FRAME_READS);
    let [row] = cold.rows.as_ref() else { panic!("one ended delegate") };
    let delegate = fixtures::ended_delegate(GOAL, CHILD);
    assert_eq!(row.value, delegate);
    assert_eq!(cold.next, Some(reads::Position::Owner(delegate.key())));

    let repeat = observe_read(&mut disk, &mut store, hot.clone());
    assert!(repeat.opens.is_empty(), "immediate repeat reuses the joined handles");
    assert_eq!(repeat.reads, JOINED_FRAME_READS);
    assert_eq!((&repeat.rows, &repeat.next), (&cold.rows, &cold.next));

    let scan = fixtures::read(
        ALICE,
        reads::Scope::ErasureKeys { keys: SCAN_TASKS.map(|task| Key::Tasks(tasks::Key::Ended(task))).into() },
    );
    let scan = observe_read(&mut disk, &mut store, scan);
    assert_eq!(scan.opens, payload_paths(&SCAN_TASKS), "one-shot reads open more logs than fit in the cache");

    let repeat = observe_read(&mut disk, &mut store, hot);
    assert!(repeat.opens.is_empty(), "repeat after the scan reopened joined logs: {:?}", repeat.opens);
    assert_eq!(repeat.reads, JOINED_FRAME_READS, "the warm view still reads and checks each frame");
    assert_eq!((repeat.rows, repeat.next), (cold.rows, cold.next));
}

#[test]
fn dropping_histories_erases_extents_places_and_durable_files() {
    let (mut disk, mut store) = setup();
    let files: Vec<_> = disk
        .tree()
        .into_iter()
        .filter(|(path, kind, _)| path.windows(5).any(|part| part == b"logs/") && *kind == skein_io::kernel::Kind::File)
        .map(|(path, _, _)| path)
        .collect();
    assert_eq!(files.len(), 2, "the commits appended both logs through skein-kv");
    for task in [CHILD, GOAL] {
        let extent = logs::extent_key(logs::history(task).unwrap());
        let place = keys::encode_own(&keys::Own::History { task }, store.limits.store.key).unwrap();
        assert!(fixtures::get_kv(&mut store, &extent).is_some());
        assert!(fixtures::get_kv(&mut store, &place).is_some());
    }
    let number = store.stores.store.last().checked_add(1).unwrap();
    let events = disk.request(
        &mut store,
        fixtures::commit(
            number,
            Box::new([
                fixtures::header(number),
                crate::Write::DropHistory { task: CHILD },
                crate::Write::DropHistory { task: GOAL },
            ]),
        ),
    );
    let [Event::Committed { number: found, .. }] = events.as_ref() else { panic!("drop committed: {events:?}") };
    assert_eq!(*found, number);
    for task in [CHILD, GOAL] {
        let extent = logs::extent_key(logs::history(task).unwrap());
        let place = keys::encode_own(&keys::Own::History { task }, store.limits.store.key).unwrap();
        assert_eq!(fixtures::get_kv(&mut store, &extent), None);
        assert_eq!(fixtures::get_kv(&mut store, &place), None);
    }
    let tree = disk.tree();
    for path in files {
        assert!(!tree.iter().any(|(standing, _, _)| standing == &path), "durable drop removed the log file");
    }
}

#[test]
fn two_tasks_missed_in_one_run_are_fetched_before_one_answer() {
    let (mut disk, mut store) = setup();
    let range = fixtures::read(
        ALICE,
        reads::Scope::ErasureKeys {
            keys: Box::new([Key::Tasks(tasks::Key::Ended(CHILD)), Key::Tasks(tasks::Key::Ended(GOAL))]),
        },
    );
    let before = answer(disk.request(&mut store, Request::Read { owner: Token::new(7), range: range.clone() }));
    let (mut above, mut below) = begin(&mut store, range);
    let starts = drive(&mut disk, &mut store, &mut above, &mut below);
    assert_eq!(starts.iter().filter(|&&at| at == 0).count(), 4);
    equal(&before, &answer(fixtures::events(&mut above)));
}
#[test]
fn a_fetched_owner_discovers_another_tasks_history() {
    let (mut disk, mut store) = setup();
    let range = fixtures::read(ALICE, reads::Scope::Task { task: CHILD });
    let before = answer(disk.request(&mut store, Request::Read { owner: Token::new(7), range: range.clone() }));
    let (mut above, mut below) = begin(&mut store, range);
    let starts = drive(&mut disk, &mut store, &mut above, &mut below);
    assert!(
        starts.iter().filter(|&&at| at == 0).count() >= 6,
        "ended owner, new terminal interval, and new ancestor task"
    );
    equal(&before, &answer(fixtures::events(&mut above)));
}
#[test]
fn an_ended_frame_is_read_directly_then_new_intervals_of_that_task_are_fetched() {
    let (mut disk, mut store) = setup();
    let number = store.stores.store.last().checked_add(1).unwrap();
    let events = disk.request(
        &mut store,
        fixtures::commit(
            number,
            Box::new([fixtures::header(number), fixtures::save(fixtures::notified_line(CHILD, 7, ALICE))]),
        ),
    );
    let [Event::Committed { .. }] = events.as_ref() else { panic!("reply saved: {events:?}") };
    let reply = fixtures::read(ALICE, reads::Scope::Reply { task: CHILD, activity: 7 });
    let reply_before = answer(disk.request(&mut store, Request::Read { owner: Token::new(7), range: reply.clone() }));
    let engine_store::Answer::Rows(engine_store::Rows::Read { rows, .. }) = &reply_before else { panic!("reply page") };
    assert_eq!(rows.len(), 1);
    let range = fixtures::read(ALICE, reads::Scope::Task { task: CHILD });
    let before = answer(disk.request(&mut store, Request::Read { owner: Token::new(7), range: range.clone() }));
    let at = store.stores.store.log_end(logs::history(CHILD).unwrap());
    let number = store.stores.store.last().checked_add(1).unwrap();
    let events = disk.request(
        &mut store,
        fixtures::commit(
            number,
            Box::new([fixtures::header(number), fixtures::save(fixtures::ended_of(CHILD, tasks::Party::Task(GOAL)))]),
        ),
    );
    let [Event::Committed { .. }] = events.as_ref() else { panic!("ended saved: {events:?}") };
    let (mut above, mut below) = begin(&mut store, range);
    let starts = drive(&mut disk, &mut store, &mut above, &mut below);
    assert_eq!(starts.first(), Some(&at));
    assert!(starts.contains(&0), "the terminal's new interval scans from the beginning");
    equal(&before, &answer(fixtures::events(&mut above)));
    let (mut above, mut below) = begin(&mut store, reply);
    let starts = drive(&mut disk, &mut store, &mut above, &mut below);
    assert_eq!(starts.iter().filter(|&&offset| offset == 0).count(), 4);
    equal(&reply_before, &answer(fixtures::events(&mut above)));
}
#[test]
fn a_commit_asked_during_a_fetch_answers_after_the_read() {
    let (mut disk, mut store) = setup();
    let range = fixtures::read(ALICE, reads::Scope::Task { task: CHILD });
    let before = answer(disk.request(&mut store, Request::Read { owner: Token::new(7), range: range.clone() }));
    let (mut above, mut below) = begin(&mut store, range);
    let number = store.stores.store.last().checked_add(1).unwrap();
    crate::down(
        &mut store,
        &fixtures::env(),
        fixtures::commit(
            number,
            Box::new([fixtures::header(number), crate::Write::Erase(Key::Tasks(tasks::Key::Ended(GOAL)))]),
        ),
        &mut above,
        &mut below,
    );
    assert!(above.is_empty());
    drive(&mut disk, &mut store, &mut above, &mut below);
    let mut events = fixtures::events(&mut above).into_iter();
    let Some(Event::Read { result, .. }) = events.next() else { panic!("read first") };
    equal(&before, &result);
    let Some(Event::Committed { number: found, .. }) = events.next() else { panic!("commit after read") };
    assert_eq!(found, number);
    assert!(events.next().is_none());
}
#[test]
fn an_unread_history_frame_fails_the_read_as_undecodable() {
    let (mut disk, mut store) = setup();
    let (mut above, mut below) = begin(&mut store, fixtures::read(ALICE, reads::Scope::Task { task: CHILD }));
    let mut damaged = false;
    for _ in 0_u32..64 {
        let Some(request) = below.store.pop() else { break };
        let mut arrived = disk.file(0, request);
        if let file::Event::Read { bytes, .. } = &mut arrived.event {
            bytes.fill(0);
            damaged = true;
        }
        crate::up(&mut store, &fixtures::env(), Io::Store(arrived), &mut above, &mut below);
    }
    assert!(damaged);
    assert_eq!(store.phase, Phase::Stopped);
    let events = fixtures::events(&mut above);
    assert!(
        if let [Event::Corrupt { owner }] = events.as_ref() { *owner == Token::new(7) } else { false },
        "{events:?}"
    );
}
