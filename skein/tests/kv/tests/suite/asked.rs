//! Requested snapshots on simulated disk (skein/docs/design/data/kv.md, 5 and 9).

use skein_kv::{Event, Op, Refusal, Request, Store};
use skein_kv_tests::world::World;
use skein_lib::Token;
use skein_sim::Faults;

use super::logs;

const ASK: Token = Token::new(80);
const SECOND_ASK: Token = Token::new(81);
const CLOSE: Token = Token::new(82);
const HOLD: Token = Token::new(83);
const READ: Token = Token::new(84);
const OPEN: Token = Token::new(1);
const KEEP: &[u8] = b"kept";
const ERASED: &[u8] = b"removed";
const LATER: &[u8] = b"later";
const BEFORE: &[u8] = b"before";
const AFTER: &[u8] = b"after";
const SNAPSHOT: &[u8] = b"snapshot";
const TEMP: &[u8] = b"snapshot.tmp";
// The first frame is 67 bytes (26 + 2 put headers + keys and values); the erase is 38.
const AUTO_CEILING: u64 = 64;
// The stores here need one chunk and at most two old segments' removals.
const STEPS_TO_SNAPSHOT: u32 = 100;

fn open(ceiling: u64) -> World {
    let mut limits = logs::limits();
    limits.snapshot_after = ceiling;
    let mut world = World::new(limits);
    logs::open(&mut world, 0);
    world
}

fn open_below_bound() -> World {
    open(logs::limits().snapshot_after)
}

fn put(key: &[u8], value: &[u8]) -> Op {
    Op::Put { key: Box::from(key), value: Box::from(value) }
}

fn commit_first(world: &mut World) {
    world.request_no_fire(Request::Commit {
        owner: logs::OWNER,
        ops: Box::new([put(KEEP, BEFORE), put(ERASED, BEFORE)]),
    });
    assert_eq!(world.pop(), Event::Committed { owner: logs::OWNER, number: 1 });
}

fn asked(world: &mut World) {
    world.request(Request::Snapshot { owner: ASK });
    assert_eq!(world.pop(), Event::Snapshotted { owner: ASK });
    assert!(world.above.is_empty());
}

fn first_snapshot_running(world: &mut World) {
    world.fire_once(); // Announce the segment beyond commit 1.
    world.fire_once(); // Open the temporary file; the header is not yet written.
}

fn await_answer(world: &mut World) {
    for _ in 0..STEPS_TO_SNAPSHOT {
        if !world.above.is_empty() {
            break;
        }
        assert!(world.step(true), "the request must keep progressing to its answer");
    }
    assert_eq!(world.pop(), Event::Snapshotted { owner: ASK });
    assert!(world.above.is_empty());
}

fn close(world: &mut World) {
    world.request(Request::Close { owner: CLOSE });
    assert_eq!(world.pop(), Event::Closed { owner: CLOSE });
    assert!(world.above.is_empty());
    assert_eq!(world.io.open_files(), 0);
}

fn log_name(first: u64) -> Box<[u8]> {
    format!("log-{first:020}").into_bytes().into_boxed_slice()
}

fn reopen(world: &mut World, last: u64) {
    world.reopen();
    assert_eq!(world.pop(), Event::Opened { owner: OPEN, last });
    assert!(world.above.is_empty());
}

fn reopen_snapshot_only(world: &mut World, last: u64) {
    let files = world.files();
    let bytes = files.get(SNAPSHOT).expect("snapshot installed before the answer").len();
    let tail = log_name(last + 1);
    assert_eq!(files.len(), 2, "only the snapshot and new segment remain at the answer");
    assert_eq!(files.get(&tail).expect("starting segment").as_ref(), b"", "no frame remains to replay");
    close(world);
    world.asked_reads = 0;
    world.asked_bytes = 0;
    reopen(world, last);
    assert!(world.asked_reads > 0, "recovery reads the installed snapshot");
    assert_eq!(world.asked_bytes, u64::try_from(bytes).expect("snapshot size fits"), "only snapshot bytes are read");
}

fn row(world: &mut World, key: &[u8], value: Option<&[u8]>) {
    world.request(Request::Get { owner: READ, key: Box::from(key) });
    assert_eq!(world.pop(), Event::Got { owner: READ, value: value.map(Box::from) }, "key {key:?}");
}

fn refused(world: &mut World, owner: Token) {
    let before = world.below.len();
    world.start(Request::Snapshot { owner });
    assert_eq!(world.pop(), Event::Refused { owner, refusal: Refusal::Unavailable });
    assert!(world.above.is_empty());
    assert_eq!(world.below.len(), before, "refusal asks for no file operation");
}

#[test]
fn an_asked_snapshot_reopens_without_replaying_a_frame() {
    for earlier in [false, true] {
        let mut world = open_below_bound();
        if earlier {
            logs::commit(&mut world, vec![put(KEEP, AFTER)], 1);
            asked(&mut world);
        }
        let first = 1 + u64::from(earlier);
        logs::commit(&mut world, vec![put(KEEP, BEFORE), put(ERASED, BEFORE), put(LATER, AFTER)], first);
        let last = first + 1;
        logs::commit(&mut world, vec![Op::Erase { key: Box::from(ERASED) }], last);

        world.start(Request::Snapshot { owner: ASK });
        await_answer(&mut world);
        reopen_snapshot_only(&mut world, last);
        row(&mut world, KEEP, Some(BEFORE));
        row(&mut world, LATER, Some(AFTER));
        row(&mut world, ERASED, None);
        close(&mut world);
    }
}

#[test]
fn an_ask_without_frames_answers_at_once_without_io() {
    for earlier in [false, true] {
        let mut world = open_below_bound();
        if earlier {
            commit_first(&mut world);
            asked(&mut world);
        }
        world.file_requests.clear();

        world.start(Request::Snapshot { owner: ASK });
        assert_eq!(world.pop(), Event::Snapshotted { owner: ASK }, "no I/O completion is needed, earlier={earlier}");
        world.drive(true);
        assert!(world.file_requests.is_empty(), "no requests even after driving, earlier={earlier}");
        assert!(world.above.is_empty());
        close(&mut world);
    }
}

fn uncovered_commit() -> World {
    let mut world = open(AUTO_CEILING);
    commit_first(&mut world);
    first_snapshot_running(&mut world);
    world
        .request_no_fire(Request::Commit { owner: logs::OWNER, ops: Box::new([Op::Erase { key: Box::from(ERASED) }]) });
    assert_eq!(world.pop(), Event::Committed { owner: logs::OWNER, number: 2 });
    world
}

#[test]
fn an_ask_waits_for_a_second_snapshot_that_covers_it() {
    let mut world = uncovered_commit();
    world.start(Request::Snapshot { owner: ASK });
    await_answer(&mut world);
    assert_eq!(world.file_requests.iter().filter(|request| request.starts_with("Rename")).count(), 2);
    reopen_snapshot_only(&mut world, 2);
    row(&mut world, KEEP, Some(BEFORE));
    row(&mut world, ERASED, None);
    close(&mut world);
}

#[test]
fn a_placed_hold_blocks_the_rename_and_the_answer() {
    let mut world = open_below_bound();
    commit_first(&mut world);
    world.request(Request::Hold { owner: HOLD });
    assert!(matches!(world.pop(), Event::Held { owner: HOLD, last: 1, .. }));

    world.request(Request::Snapshot { owner: ASK });
    assert!(world.above.is_empty(), "the answer waits for release");
    assert!(world.file(TEMP).is_some(), "the temporary was written under the hold");
    assert!(world.file(SNAPSHOT).is_none(), "it cannot take the snapshot name yet");
    assert!(world.file(&log_name(1)).is_some(), "the held segment stays in place");
    assert_eq!(world.io.open_files(), 1, "the temporary is already synced and closed");

    world.start(Request::Release { owner: HOLD });
    assert_eq!(world.pop(), Event::Released { owner: HOLD });
    await_answer(&mut world);
    assert!(world.file(SNAPSHOT).is_some());
    assert!(world.file(TEMP).is_none());
    assert!(world.file(&log_name(1)).is_none());
    close(&mut world);
}

#[test]
fn a_second_ask_cannot_displace_the_first() {
    let mut world = open_below_bound();
    commit_first(&mut world);
    world.start(Request::Snapshot { owner: ASK });
    refused(&mut world, SECOND_ASK);
    await_answer(&mut world);
    close(&mut world);
}

#[test]
fn a_closing_store_refuses_an_ask_without_io() {
    let mut world = open_below_bound();
    world.start(Request::Commit { owner: logs::OWNER, ops: Box::new([put(KEEP, BEFORE)]) });
    world.start(Request::Close { owner: CLOSE });
    refused(&mut world, ASK);
    world.drive(true);
    assert_eq!(world.pop(), Event::Committed { owner: logs::OWNER, number: 1 });
    assert_eq!(world.pop(), Event::Closed { owner: CLOSE });
    assert!(world.file(SNAPSHOT).is_none());
}

#[test]
fn close_finishes_only_the_snapshot_already_running() {
    let mut world = uncovered_commit();
    world.start(Request::Snapshot { owner: ASK });
    world.request(Request::Close { owner: CLOSE });

    assert_eq!(world.pop(), Event::Failed { owner: ASK, number: 2 });
    assert_eq!(world.pop(), Event::Closed { owner: CLOSE });
    assert!(world.above.is_empty());
    assert_eq!(world.file_requests.iter().filter(|request| request.starts_with("Rename")).count(), 1);
    assert_eq!(world.io.open_files(), 0);
}

#[test]
fn a_closed_store_refuses_an_ask_without_io() {
    let mut world = World::new(logs::limits());
    refused(&mut world, ASK);
}

#[test]
fn a_memory_store_refuses_an_ask_without_io() {
    let mut world = World::new(logs::limits());
    world.store = Store::memory(&world.env.limits);
    refused(&mut world, ASK);
}

#[test]
fn commits_are_answered_while_an_asked_snapshot_runs() {
    let mut world = open_below_bound();
    commit_first(&mut world);
    world.request_no_fire(Request::Snapshot { owner: ASK });
    world.fire_once(); // Open the temporary file before the next commit.
    assert!(world.file(TEMP).is_some());

    world.request_no_fire(Request::Commit { owner: logs::OWNER, ops: Box::new([put(LATER, AFTER)]) });
    assert_eq!(world.pop(), Event::Committed { owner: logs::OWNER, number: 2 });
    assert!(world.above.is_empty(), "the commit is answered before the snapshot finishes");
    await_answer(&mut world);
    assert_eq!(world.file(&log_name(1)), None, "the segment with commit 1 is replaced by the snapshot");
    assert_eq!(world.file_requests.iter().filter(|request| request.starts_with("Rename")).count(), 1);
    close(&mut world);
    reopen(&mut world, 2);
    row(&mut world, KEEP, Some(BEFORE));
    row(&mut world, ERASED, Some(BEFORE));
    row(&mut world, LATER, Some(AFTER));
    close(&mut world);
}

#[test]
fn a_snapshot_write_fault_fails_the_ask_then_recovers() {
    let mut world = open_below_bound();
    commit_first(&mut world);
    world.request_no_fire(Request::Snapshot { owner: ASK });
    world.fire_once(); // Open the temporary file; the header write is next.
    skein_kv::fire(&mut world.store, &world.env, &mut world.above, &mut world.below);
    assert!(matches!(world.below.iter().next(), Some(skein_io::file::Request::WriteAt { offset: 0, .. })));
    world.sim.set_faults(Faults { io_error: 1000, ..Faults::NONE });
    assert!(world.step(false), "the header write fails before recovery runs");
    world.sim.set_faults(Faults::NONE);
    world.drive(true);

    assert_eq!(world.pop(), Event::Failed { owner: ASK, number: 1 });
    assert_eq!(world.pop(), Event::Recovered { last: 1 });
    assert!(world.above.is_empty(), "repair does not answer the ask again");
    close(&mut world);
    reopen(&mut world, 1);
    row(&mut world, KEEP, Some(BEFORE));
    row(&mut world, ERASED, Some(BEFORE));
    close(&mut world);
}
