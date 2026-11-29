//! The store's transitions (skein/docs/design/data/kv.md, 2–5).
//! At most one file request is outstanding.

use alloc::boxed::Box;
#[expect(
    clippy::disallowed_types,
    reason = "segments follow directory listings; recovery holds at most Limits::commit plus one read"
)]
use alloc::vec::Vec;
use core::mem;
use skein_io::file;
use skein_io::kernel::{Error, Fd};
use skein_lib::{Env, Queue, Token, usize_of};

use crate::boundary::{Event, Exhausted, Failure, Large, Op, Page, Range, Refusal, Request};
use crate::frame;
use crate::logs::{Append, Logs, Read};
use crate::map::{KvMap, Queued};
use crate::snapshot;
use crate::{Census, CensusRule, Direction, HELD_REMOVALS, HeldSegment, Limits, LogFrame, LogRule};

mod compaction;
mod payload;

use compaction::Compaction;

const IO_OWNER: Token = Token::new(0x4b56);

#[derive(Debug)]
struct Pending {
    owner: Token,
    number: u64,
    ops: Box<[Op]>,
    frame: Box<[u8]>,
    appends: Box<[Append]>,
    drops: Box<[u64]>,
}

#[expect(clippy::disallowed_types, reason = "replay retains at most Limits::commit plus one read")]
#[derive(Debug)]
enum Phase {
    Payload { task: Box<payload::Task>, resume: Resume },
    Listing,
    OpeningLog { name: Box<[u8]>, next: usize },
    ReadingLog { file: Token, len: u64, at: u64, bytes: Vec<u8>, next: usize },
    ClosingRecovered { next: usize },
    RemovingTail { name: Box<[u8]> },
    Creating { name: Box<[u8]> },
    Announcing { file: Token },
    Ready { log: Log },
    Writing { log: Log, batch: Queue<Pending> },
    Syncing { log: Log, batch: Queue<Pending> },
    Closing,
    RecoveryClosing,
    RolloverClosing,
    SnapIo { log: Log },
    SnapshotFailureClosing { log: Log },
    OpenFailureClosing { failure: Failure },
    OpeningSnapshot,
    ReadingSnapshot { file: Token, len: u64, at: u64, reader: snapshot::Reader },
    ClosingSnapshot { next: usize },
    RemovingTempOnOpen { snapshot: bool },
}

impl Phase {
    /// The segment still appended to, once earlier commits have been answered.
    fn held_log(&self) -> Option<Log> {
        match self {
            Self::Ready { log } | Self::SnapIo { log } | Self::Payload { resume: Resume::Ready { log }, .. } => {
                Some(*log)
            }
            Self::Payload {
                resume:
                    Resume::Batch { .. }
                    | Resume::Recovery
                    | Resume::Closing { .. }
                    | Resume::Repair
                    | Resume::OpenFailed { .. },
                ..
            }
            | Self::Listing
            | Self::OpeningLog { .. }
            | Self::ReadingLog { .. }
            | Self::ClosingRecovered { .. }
            | Self::RemovingTail { .. }
            | Self::Creating { .. }
            | Self::Announcing { .. }
            | Self::Writing { .. }
            | Self::Syncing { .. }
            | Self::Closing
            | Self::RecoveryClosing
            | Self::RolloverClosing
            | Self::SnapshotFailureClosing { .. }
            | Self::OpenFailureClosing { .. }
            | Self::OpeningSnapshot
            | Self::ReadingSnapshot { .. }
            | Self::ClosingSnapshot { .. }
            | Self::RemovingTempOnOpen { .. } => None,
        }
    }

    /// The open log, when no file request is outstanding and none must be.
    fn ready(&self) -> Option<Log> {
        match self {
            Self::Ready { log } => Some(*log),
            Self::Payload { .. }
            | Self::Listing
            | Self::OpeningLog { .. }
            | Self::ReadingLog { .. }
            | Self::ClosingRecovered { .. }
            | Self::RemovingTail { .. }
            | Self::Creating { .. }
            | Self::Announcing { .. }
            | Self::Writing { .. }
            | Self::Syncing { .. }
            | Self::Closing
            | Self::RecoveryClosing
            | Self::RolloverClosing
            | Self::SnapIo { .. }
            | Self::SnapshotFailureClosing { .. }
            | Self::OpenFailureClosing { .. }
            | Self::OpeningSnapshot
            | Self::ReadingSnapshot { .. }
            | Self::ClosingSnapshot { .. }
            | Self::RemovingTempOnOpen { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Log {
    file: Token,
    first: u64,
    offset: u64,
}

/// One store under one directory. It sends file requests below and events
/// above; the caller's queues may be uncapped.
#[derive(Debug)]
pub struct Store {
    state: State,
    repair: Repair,
    last: u64,
    map: KvMap,
    rule: Option<Box<CensusRule>>,
    queue: Queue<Pending>,
    queued_bytes: u64,
    admitted: Queued,
    logs: Logs,
    cache: payload::Cache,
    reads: Queue<Read>,
    drops: Queue<u64>,
    hold: Hold,
    held_drops: Queue<u64>,
}

/// An ordered barrier without a commit number of its own (data/kv.md, 2.3).
#[derive(Debug)]
enum Hold {
    None,
    Waiting { owner: Token, last: u64 },
    Placed,
}

impl Hold {
    fn placed(&self) -> bool {
        match self {
            Self::Placed => true,
            Self::None | Self::Waiting { .. } => false,
        }
    }
}

/// The store's life (skein/docs/foundation/programming-model.md, 5.4).
#[expect(
    clippy::large_enum_variant,
    reason = "the open state owns its directory and phase inline without another allocation"
)]
#[derive(Debug)]
enum State {
    Closed,
    Memory,
    Open { dir: Dir, phase: Phase },
}

#[derive(Debug)]
enum Resume {
    Batch { log: Log, batch: Queue<Pending> },
    Ready { log: Log },
    Recovery,
    Closing { log: Log },
    Repair,
    OpenFailed { failure: Failure },
}

/// What an open directory holds in every phase.
#[derive(Debug)]
struct Dir {
    root: Fd,
    serving: Serving,
    close_owner: Option<Token>,
    snapshot_ask: Option<SnapshotAsk>,
    #[expect(
        clippy::disallowed_types,
        reason = "segment names hold the bounded directory listing plus logs since the snapshot's start"
    )]
    segments: Vec<Box<[u8]>>,
    compaction: Compaction,
    log_bytes: u64,
    snapshot_start: Option<u64>,
}

/// One requested snapshot and the commit it must cover (skein/docs/design/data/kv.md, 5).
#[derive(Debug)]
struct SnapshotAsk {
    owner: Token,
    last: u64,
}

/// Who hears when the store serves (skein/docs/design/data/kv.md, 2).
#[derive(Debug)]
enum Serving {
    Yes,
    Opening { owner: Token },
    Recovering,
}

/// Whether recovery needs a snapshot before serving (skein/docs/design/data/kv.md, 3 and 4).
#[derive(Debug)]
enum Repair {
    Clean,
    Required,
}

impl Dir {
    #[expect(
        clippy::disallowed_types,
        reason = "segment names hold the bounded directory listing plus logs since the snapshot's start"
    )]
    fn new(root: Fd, owner: Token) -> Dir {
        Dir {
            root,
            serving: Serving::Opening { owner },
            close_owner: None,
            snapshot_ask: None,
            segments: Vec::new(),
            compaction: Compaction::Idle,
            log_bytes: 0,
            snapshot_start: None,
        }
    }

    fn answer_snapshot(&mut self, above: &mut Queue<Event>) {
        if !self.compaction.is_idle() {
            return;
        }
        let Some(ask) = &self.snapshot_ask else { return };
        if self.snapshot_start.unwrap_or(0) > ask.last {
            // The replacement and old-segment cleanup are both complete.
            above.push(Event::Snapshotted { owner: ask.owner });
            self.snapshot_ask = None;
        } else if self.close_owner.is_some() {
            self.fail_snapshot(above);
        }
    }

    fn fail_snapshot(&mut self, above: &mut Queue<Event>) {
        if let Some(SnapshotAsk { owner, last }) = self.snapshot_ask.take() {
            above.push(Event::Failed { owner, number: last });
        }
    }

    fn at(self, phase: Phase) -> State {
        State::Open { dir: self, phase }
    }
}

/// What the one outstanding request came back with.
enum Done {
    Listed { entries: Box<[file::Entry]> },
    Opened { file: Token, len: u64 },
    Read { bytes: Box<[u8]> },
    Finished,
    Failed { error: Error },
}

fn done(event: file::Event) -> Done {
    match event {
        file::Event::Listed { entries, .. } => Done::Listed { entries },
        file::Event::Opened { file, len, .. } => Done::Opened { file, len },
        file::Event::Read { bytes, .. } => Done::Read { bytes },
        file::Event::Written { .. }
        | file::Event::Made { .. }
        | file::Event::Synced { .. }
        | file::Event::Closed { .. }
        | file::Event::Removed { .. }
        | file::Event::Linked { .. }
        | file::Event::Renamed { .. } => Done::Finished,
        file::Event::Failed { error, .. } => Done::Failed { error },
        file::Event::Cancelled { .. } => unreachable!("the store never cancels a file request"),
        file::Event::Locked { .. }
        | file::Event::Busy { .. }
        | file::Event::Refused { .. }
        | file::Event::Loaded { .. }
        | file::Event::Scanned { .. }
        | file::Event::Stored { .. }
        | file::Event::Conflict { .. }
        | file::Event::TooLarge { .. }
        | file::Event::Stated { .. }
        | file::Event::Cut { .. } => unreachable!("the store sends only streaming file and directory requests"),
    }
}

/// The inputs and outputs borrowed for one transition, never kept in state.
struct Step<'a> {
    env: &'a Env<Limits>,
    above: &'a mut Queue<Event>,
    below: &'a mut Queue<file::Request>,
}

impl Store {
    #[must_use]
    pub fn new(limits: &Limits) -> Store {
        assert!(limits.is_usable(), "a store needs usable limits");
        Store {
            state: State::Closed,
            repair: Repair::Clean,
            last: 0,
            map: KvMap::new(limits),
            rule: None,
            queue: Queue::with_capacity(limits.queued),
            queued_bytes: 0,
            admitted: Queued::new(),
            logs: Logs::new(limits),
            cache: payload::Cache::new(),
            reads: Queue::uncapped(),
            drops: Queue::uncapped(),
            hold: Hold::None,
            held_drops: Queue::uncapped(),
        }
    }

    #[cfg(test)]
    pub(crate) fn projected_keys(&self) -> u32 {
        self.admitted.keys()
    }

    #[cfg(test)]
    pub(crate) fn exhaust_numbers(&mut self) {
        self.last = u64::MAX;
    }

    #[cfg(test)]
    pub(crate) fn memory_log_bytes(&mut self, log: u64) -> Option<&mut [u8]> {
        self.logs.memory_bytes(log)
    }

    /// An in-memory store for protocol tests; commits are applied at once.
    #[must_use]
    pub fn memory(limits: &Limits) -> Store {
        let mut store = Store::new(limits);
        store.state = State::Memory;
        store.keep_reads(true);
        store
    }

    /// Enable or disable keeping checked payload records in memory (data/kv.md, 6.5).
    /// Disabling forgets all records; this has no effect on a directory store.
    pub fn keep_reads(&mut self, keep: bool) {
        match self.state {
            State::Memory => self.logs.keep_reads(keep),
            State::Closed | State::Open { .. } => {}
        }
    }

    /// Forget checked payload records without changing whether reads are kept.
    pub fn forget_reads(&mut self) {
        self.logs.forget_reads();
    }

    /// The number of checked payload records kept by this store.
    #[must_use]
    pub fn kept_reads(&self) -> u64 {
        self.logs.kept_reads()
    }

    /// Copy an in-memory store's durable map, census and payload logs, with no
    /// pending operations or kept records. Later writes belong to the copy alone.
    /// Directory-backed stores cannot be copied through this test fixture face.
    #[must_use]
    pub fn fork_memory(&self, limits: &Limits) -> Option<Store> {
        match self.state {
            State::Memory => {}
            State::Closed | State::Open { .. } => return None,
        }
        assert!(
            self.queue.is_empty() && self.reads.is_empty() && self.drops.is_empty(),
            "memory operations finish inline"
        );
        let mut copy = Store::memory(limits);
        copy.last = self.last;
        copy.map = self.map.clone();
        copy.rule.clone_from(&self.rule);
        copy.logs = self.logs.fork_memory();
        Some(copy)
    }

    /// Enable the census before opening, or before the first in-memory commit
    /// (skein/docs/design/data/kv.md, 2.2). Prefix lengths are clamped to `1..=CENSUS_PREFIX`.
    pub fn count(&mut self, rule: CensusRule) {
        assert!(self.last == 0 && self.map.len() == 0, "counting starts before the map is loaded");
        self.rule = Some(Box::new(rule));
    }

    /// Give the extent prefix before opening or the first memory commit (data/kv.md, 6.1).
    pub fn logs(&mut self, rule: LogRule) {
        assert!(
            self.last == 0 && self.map.len() == 0 && self.queue.is_empty(),
            "log rule precedes loading and commits"
        );
        self.logs.rule = Some(rule);
    }
    pub fn frame(&self, record: &[u8]) -> Result<LogFrame, Refusal> {
        self.logs.frame(record)
    }
    #[must_use]
    pub fn log_end(&self, log: u64) -> u64 {
        self.logs.end(&self.map, log)
    }

    #[must_use]
    pub fn census(&self) -> &Census {
        &self.map.census
    }

    #[must_use]
    pub const fn last(&self) -> u64 {
        self.last
    }

    /// Whether this is still the durable value and no admitted commit touches it.
    #[must_use]
    pub fn unchanged(&self, key: &[u8], value: &[u8]) -> bool {
        !self.admitted.writing(key) && self.map.get(key) == Some(value)
    }

    /// Room after a required commit for optional operations on disjoint keys.
    /// `frame` bounds the translated map frame (not the payloads); the result
    /// is spare frame bytes and spare map growth, without reserving either.
    #[must_use]
    pub fn spare_for(&self, limits: &Limits, ops: &[Op], frame: u64) -> Option<(u64, u64)> {
        use skein_lib::{Map, len_u64};
        let mut rows = Map::uncapped();
        let mut logs = Map::uncapped();
        let mut bytes = frame;
        for op in ops {
            match op {
                Op::Put { key, value } => {
                    rows.insert(key.as_ref(), Some(len_u64(value.len()))).ok()?;
                }
                Op::Erase { key } => {
                    rows.insert(key.as_ref(), None).ok()?;
                }
                Op::Append { log, frame } => {
                    logs.insert(*log, Some(8)).ok()?;
                    bytes = bytes.checked_add(frame.len())?;
                }
                Op::Drop { log } => {
                    logs.insert(*log, None).ok()?;
                }
            }
        }
        let mut spare = u64::from(limits.commit).checked_sub(frame)?;
        if let State::Open { .. } = &self.state {
            spare = spare.min(limits.queued_bytes.checked_sub(self.queued_bytes.checked_add(bytes)?)?);
        }
        let mut used = i128::from(self.admitted.projected_used(&self.map));
        for (key, value) in &rows {
            used = used.checked_add(self.admitted.delta(&self.map, key, *value))?;
        }
        for (log, value) in &logs {
            let key = self.logs.key(*log)?;
            used = used.checked_add(self.admitted.delta(&self.map, &key, *value))?;
        }
        Some((spare, limits.budget.checked_sub(u64::try_from(used).ok()?)?))
    }

    #[must_use]
    pub fn used(&self) -> u64 {
        self.map.used()
    }

    #[must_use]
    pub fn len(&self) -> u32 {
        self.map.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.len() == 0
    }

    fn end_hold(&mut self, above: &mut Queue<Event>) {
        match mem::replace(&mut self.hold, Hold::None) {
            Hold::Waiting { owner, .. } => above.push(Event::Refused { owner, refusal: Refusal::Unavailable }),
            Hold::None | Hold::Placed => {}
        }
        self.held_drops.clear();
    }

    /// True even past the bound: recovery's sweep owns excess removals.
    fn defer_drop(&mut self, log: u64) -> bool {
        if !self.hold.placed() {
            return false;
        }
        if usize_of(self.held_drops.len()) < HELD_REMOVALS {
            self.held_drops.push(log);
        }
        true
    }

    fn next_number(&self, phase: &Phase) -> Option<u64> {
        let in_flight = match phase {
            Phase::Writing { batch, .. }
            | Phase::Syncing { batch, .. }
            | Phase::Payload { resume: Resume::Batch { batch, .. }, .. } => u64::from(batch.len()),
            Phase::Payload {
                resume:
                    Resume::Ready { .. }
                    | Resume::Recovery
                    | Resume::Closing { .. }
                    | Resume::Repair
                    | Resume::OpenFailed { .. },
                ..
            }
            | Phase::Listing
            | Phase::OpeningLog { .. }
            | Phase::ReadingLog { .. }
            | Phase::ClosingRecovered { .. }
            | Phase::RemovingTail { .. }
            | Phase::Creating { .. }
            | Phase::Announcing { .. }
            | Phase::Ready { .. }
            | Phase::Closing
            | Phase::RecoveryClosing
            | Phase::RolloverClosing
            | Phase::SnapIo { .. }
            | Phase::SnapshotFailureClosing { .. }
            | Phase::OpenFailureClosing { .. }
            | Phase::OpeningSnapshot
            | Phase::ReadingSnapshot { .. }
            | Phase::ClosingSnapshot { .. }
            | Phase::RemovingTempOnOpen { .. } => 0,
        };
        self.last.checked_add(in_flight)?.checked_add(u64::from(self.queue.len()))?.checked_add(1)
    }

    fn start_batch(&mut self, dir: Dir, log: Log, limits: &Limits, below: &mut Queue<file::Request>) -> State {
        if self.queue.is_empty() {
            return dir.at(Phase::Ready { log });
        }
        let Log { file, offset, first: _ } = log;
        if offset >= limits.segment {
            below.push(file::Request::Close { owner: IO_OWNER, file });
            return dir.at(Phase::RolloverClosing);
        }
        let mut batch = Queue::with_capacity(limits.queued);
        let mut count = 0_u32;
        for pending in &self.queue {
            match self.hold {
                Hold::Waiting { last, .. } if pending.number > last => break,
                Hold::None | Hold::Placed | Hold::Waiting { .. } => {}
            }
            count = count.checked_add(1).expect("queue count fits");
            if !pending.drops.is_empty() {
                break;
            }
        }
        if count == 0 {
            return dir.at(Phase::Ready { log });
        }
        for _ in 0..count {
            let pending = self.queue.pop().expect("batch takes the queue's initial prefix");
            let mut bytes = skein_lib::len_u64(pending.frame.len());
            for append in &pending.appends {
                bytes = bytes.checked_add(append.frame.len()).expect("admitted bytes fit");
            }
            self.queued_bytes = self.queued_bytes.checked_sub(bytes).expect("queued bytes include this commit");
            batch.push(pending);
        }
        let task = payload::Task::batch(&batch);
        let mut step_above = Queue::uncapped();
        let env = Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits: *limits };
        let mut step = Step { env: &env, above: &mut step_above, below };
        start_payload(self, dir, task, Resume::Batch { log, batch }, &mut step)
    }

    fn recover(&mut self, mut dir: Dir, step: &mut Step<'_>) -> State {
        self.last = 0;
        self.hold = Hold::None;
        self.held_drops.clear();
        self.logs.clear();
        self.map = KvMap::new(&step.env.limits);
        dir.segments.clear();
        dir.compaction = Compaction::Idle;
        dir.log_bytes = 0;
        dir.snapshot_start = None;
        step.below.push(file::Request::List { owner: IO_OWNER, root: dir.root });
        dir.at(Phase::Listing)
    }

    fn finish_recovery(&mut self, mut dir: Dir, step: &mut Step<'_>) -> State {
        let next = self.last.checked_add(1).expect("commit number did not overflow");
        match self.repair {
            Repair::Clean => {}
            Repair::Required => dir.compaction = Compaction::Due { start: next },
        }
        let name = segment_name(next);
        for (index, entry) in dir.segments.iter().enumerate() {
            if entry.as_ref() == name.as_ref() {
                step.below.push(file::Request::Remove {
                    owner: IO_OWNER,
                    root: dir.root,
                    name: dir.segments.remove(index),
                    directory: false,
                });
                return dir.at(Phase::RemovingTail { name });
            }
        }
        create_segment(dir, name, step.below)
    }

    fn next_log(&mut self, mut dir: Dir, next: usize, step: &mut Step<'_>) -> State {
        let Some(name) = dir.segments.get(next).cloned() else {
            if dir.log_bytes >= step.env.limits.snapshot_bound(self.map.live()) {
                // Recovery creates the snapshot's starting segment without another rollover.
                dir.compaction =
                    Compaction::Due { start: self.last.checked_add(1).expect("commit number did not overflow") };
            }
            if self.logs.rule.is_some() {
                return start_payload(self, dir, payload::Task::sweep(), Resume::Recovery, step);
            }
            return self.finish_recovery(dir, step);
        };
        let next = next.checked_add(1).expect("segment index fits");
        step.below.push(file::Request::OpenRead { owner: IO_OWNER, root: dir.root, name: name.clone() });
        dir.at(Phase::OpeningLog { name, next })
    }

    fn start_recovery(&mut self, dir: Dir, snapshot: bool, step: &mut Step<'_>) -> State {
        if snapshot {
            step.below.push(file::Request::OpenRead {
                owner: IO_OWNER,
                root: dir.root,
                name: Box::from(&b"snapshot"[..]),
            });
            dir.at(Phase::OpeningSnapshot)
        } else {
            self.next_log(dir, 0, step)
        }
    }

    fn apply_snapshot(&mut self, reader: &mut snapshot::Reader, read: &[u8], limits: &Limits) -> Result<(), Failure> {
        let mut input = read;
        // Each part consumes bytes of this read; an incomplete part ends the pass.
        for _ in 0..read.len() {
            if input.is_empty() {
                break;
            }
            let part = reader.next(&mut input, limits.chunk).ok_or(Failure::Corrupt)?;
            match part {
                snapshot::Part::NeedMore => break,
                snapshot::Part::Start { start } => {
                    self.last = start.checked_sub(1).expect("the checked snapshot starts past zero");
                    self.map.census.restart(start);
                }
                snapshot::Part::Rows { rows } => {
                    for row in rows {
                        let op = Op::Put { key: row.key, value: row.value };
                        let Ok(used) = self.map.check(core::slice::from_ref(&op), limits) else {
                            return Err(Failure::Full);
                        };
                        self.map.apply(core::slice::from_ref(&op), used, self.rule.as_deref(), false);
                    }
                }
                snapshot::Part::End => {}
            }
        }
        Ok(())
    }

    #[expect(clippy::disallowed_types, reason = "replay retains at most Limits::commit plus one read")]
    fn replay(&mut self, dir: &mut Dir, bytes: &mut Vec<u8>, limits: &Limits) -> Result<bool, Failure> {
        let mut at: usize = 0;
        // Each complete frame consumes bytes; an incomplete frame ends the pass.
        for _ in 0..bytes.len() {
            if at == bytes.len() {
                break;
            }
            let Some(head_end) = at.checked_add(usize_of(frame::HEADER)) else {
                return Ok(false);
            };
            let Some(head) = bytes.get(at..head_end) else {
                break;
            };
            let Some(length) = frame::frame_len(head, limits.commit) else {
                return Ok(false);
            };
            let Some(end) = at.checked_add(length) else { return Ok(false) };
            let Some(encoded) = bytes.get(at..end) else {
                break;
            };
            let Some(decoded) = frame::decode(encoded, limits.commit) else {
                return Ok(false);
            };
            if decoded.ops.len() > usize_of(limits.ops) {
                return Ok(false);
            }
            if decoded.number != self.last.checked_add(1).ok_or(Failure::Corrupt)? {
                return Ok(false);
            }
            let Ok(used) = self.map.check(&decoded.ops, limits) else {
                return Err(Failure::Full);
            };
            self.map.apply(&decoded.ops, used, self.rule.as_deref(), true);
            self.last = decoded.number;
            dir.log_bytes = dir.log_bytes.checked_add(skein_lib::len_u64(length)).expect("log bytes fit u64");
            at = end;
        }
        // Keep only the unapplied suffix between reads, moving it once per
        // read rather than once per frame; the applied allocation is released.
        if at != 0 {
            *bytes = bytes.split_off(at);
        }
        frame::reserve_frame(bytes, limits.commit);
        Ok(true)
    }
}

fn segment_name(number: u64) -> Box<[u8]> {
    let mut name = *b"log-00000000000000000000";
    let mut number = number;
    for pos in (4..name.len()).rev() {
        let digit = u8::try_from(number % 10).expect("decimal digit fits byte");
        *name.get_mut(pos).expect("position is inside segment name") =
            b'0'.checked_add(digit).expect("digit fits ASCII");
        number /= 10;
    }
    Box::from(name)
}

fn log_number(name: &[u8]) -> Option<u64> {
    if name.len() != 24 || name.get(..4)? != b"log-" {
        return None;
    }
    let mut number = 0_u64;
    for &byte in name.get(4..)? {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number.checked_mul(10)?.checked_add(u64::from(byte.checked_sub(b'0')?))?;
    }
    Some(number)
}

/// What a recovery read asks: the target, or what the file holds past `at` (data/kv.md, 3).
fn read_size(target: u32, len: u64, at: u64) -> u32 {
    let left = len.checked_sub(at).expect("recovery reads only within the file");
    u32::try_from(u64::from(target).min(left)).expect("a recovery read is at most the target")
}

/// Where this read ends, if it is a read this file can give.
fn read_end(source: &ReadAt, read: &[u8]) -> Option<u64> {
    let end = source.at.checked_add(skein_lib::len_u64(read.len()))?;
    if read.is_empty() || end > source.len { None } else { Some(end) }
}

/// Ask the next read of `file`, at `at`.
fn read_next(file: Token, len: u64, at: u64, step: &mut Step<'_>) {
    step.below.push(file::Request::ReadAt {
        owner: IO_OWNER,
        file,
        offset: at,
        max: read_size(step.env.limits.chunk_target(), len, at),
    });
}

/// The owner's request.
pub fn down(
    store: &mut Store,
    env: &Env<Limits>,
    request: Request,
    above: &mut Queue<Event>,
    below: &mut Queue<file::Request>,
) {
    let state = mem::replace(&mut store.state, State::Closed);
    let mut step = Step { env, above, below };
    store.state = match request {
        Request::Open { owner, root } => match state {
            State::Closed | State::Memory => store.recover(Dir::new(root, owner), &mut step),
            state @ State::Open { .. } => {
                step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
                state
            }
        },
        Request::Commit { owner, ops } => match state {
            State::Closed => {
                step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
                State::Closed
            }
            State::Memory => {
                commit_memory(store, &env.limits, owner, ops, step.above);
                State::Memory
            }
            State::Open { dir, phase } => commit_disk(store, dir, phase, owner, ops, &mut step),
        },
        Request::ReadLog { owner, log, at, direction, max, rows } => {
            read_requested(store, state, owner, log, at, direction, max, rows, &mut step)
        }
        Request::Get { owner, key } => {
            let available = match &state {
                State::Closed => false,
                State::Memory => true,
                State::Open { dir, phase } => available(dir, phase),
            };
            get(store, owner, key, available, &mut step);
            state
        }
        Request::Load { owner, range, max } => {
            let available = match &state {
                State::Closed => false,
                State::Memory => true,
                State::Open { dir, phase } => available(dir, phase),
            };
            load(store, owner, range, max, available, &mut step);
            state
        }
        Request::Hold { owner } => hold_requested(store, state, owner, &mut step),
        Request::Release { owner } => {
            if store.hold.placed() {
                store.hold = Hold::None;
                step.above.push(Event::Released { owner });
                match state {
                    State::Open { dir, phase } => match phase.ready() {
                        Some(log) => follow_ready(store, dir, log, &mut step),
                        None => dir.at(phase),
                    },
                    state @ (State::Memory | State::Closed) => state,
                }
            } else {
                step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
                state
            }
        }
        Request::Snapshot { owner } => snapshot_requested(store, state, owner, &mut step),
        Request::Close { owner } => match state {
            State::Closed => {
                step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
                State::Closed
            }
            State::Memory => {
                store.hold = Hold::None;
                store.logs.keep_reads(false);
                step.above.push(Event::Closed { owner });
                State::Closed
            }
            State::Open { dir, phase } => close_requested(store, dir, phase, owner, &mut step),
        },
    };
}

fn snapshot_requested(store: &mut Store, state: State, owner: Token, step: &mut Step<'_>) -> State {
    match state {
        State::Open { mut dir, phase }
            if available(&dir, &phase) && dir.close_owner.is_none() && dir.snapshot_ask.is_none() =>
        {
            if dir.compaction.is_idle() && dir.log_bytes == 0 {
                step.above.push(Event::Snapshotted { owner });
                return dir.at(phase);
            }
            dir.snapshot_ask = Some(SnapshotAsk { owner, last: store.last });
            match phase.ready() {
                Some(log) => follow_ready(store, dir, log, step),
                None => dir.at(phase),
            }
        }
        state @ (State::Open { .. } | State::Closed | State::Memory) => {
            step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
            state
        }
    }
}

fn hold_requested(store: &mut Store, state: State, owner: Token, step: &mut Step<'_>) -> State {
    let none = match store.hold {
        Hold::None => true,
        Hold::Waiting { .. } | Hold::Placed => false,
    };
    let usable = match &state {
        State::Closed => false,
        State::Memory => true,
        State::Open { dir, phase } => available(dir, phase) && dir.close_owner.is_none(),
    };
    if !none || !usable {
        step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return state;
    }
    match state {
        State::Closed => unreachable!("unavailable hold refused"),
        State::Memory => {
            store.hold = Hold::Placed;
            step.above.push(Event::Held { owner, last: store.last, snapshot: false, segments: Box::new([]) });
            State::Memory
        }
        State::Open { dir, phase } => {
            let last = match store.next_number(&phase) {
                Some(next) => next.checked_sub(1).expect("next commit is positive"),
                None => u64::MAX,
            };
            store.hold = Hold::Waiting { owner, last };
            let renaming = match phase {
                Phase::SnapIo { .. } => dir.compaction.renaming(),
                Phase::Payload { .. }
                | Phase::Listing
                | Phase::OpeningLog { .. }
                | Phase::ReadingLog { .. }
                | Phase::ClosingRecovered { .. }
                | Phase::RemovingTail { .. }
                | Phase::Creating { .. }
                | Phase::Announcing { .. }
                | Phase::Ready { .. }
                | Phase::Writing { .. }
                | Phase::Syncing { .. }
                | Phase::Closing
                | Phase::RecoveryClosing
                | Phase::RolloverClosing
                | Phase::SnapshotFailureClosing { .. }
                | Phase::OpenFailureClosing { .. }
                | Phase::OpeningSnapshot
                | Phase::ReadingSnapshot { .. }
                | Phase::ClosingSnapshot { .. }
                | Phase::RemovingTempOnOpen { .. } => false,
            };
            place_hold(store, &dir, phase.held_log(), renaming, step.above);
            dir.at(phase)
        }
    }
}

#[expect(clippy::disallowed_types, reason = "held segments are bounded by the directory's segment list")]
fn place_hold(store: &mut Store, dir: &Dir, log: Option<Log>, renaming: bool, above: &mut Queue<Event>) {
    let (owner, last) = match store.hold {
        Hold::Waiting { owner, last } if last == store.last && !renaming => (owner, last),
        Hold::Waiting { .. } | Hold::None | Hold::Placed => return,
    };
    let mut segments = Vec::new();
    for name in &dir.segments {
        let first = log_number(name).expect("a segment has a numbered name");
        if first <= last && first >= dir.snapshot_start.unwrap_or(0) {
            let end = match log {
                Some(log) if log.first == first => Some(log.offset),
                Some(_) | None => None,
            };
            segments.push(HeldSegment { first, end });
        }
    }
    store.hold = if dir.close_owner.is_some() { Hold::None } else { Hold::Placed };
    above.push(Event::Held {
        owner,
        last,
        snapshot: dir.snapshot_start.is_some(),
        segments: segments.into_boxed_slice(),
    });
}

fn available(dir: &Dir, phase: &Phase) -> bool {
    match dir.serving {
        Serving::Opening { .. } | Serving::Recovering => false,
        Serving::Yes => match phase {
            Phase::Payload { .. }
            | Phase::Ready { .. }
            | Phase::Writing { .. }
            | Phase::Syncing { .. }
            | Phase::RolloverClosing
            | Phase::Creating { .. }
            | Phase::Announcing { .. }
            | Phase::SnapIo { .. } => true,
            Phase::Listing
            | Phase::OpeningLog { .. }
            | Phase::ReadingLog { .. }
            | Phase::ClosingRecovered { .. }
            | Phase::RemovingTail { .. }
            | Phase::Closing
            | Phase::RecoveryClosing
            | Phase::OpeningSnapshot
            | Phase::ReadingSnapshot { .. }
            | Phase::ClosingSnapshot { .. }
            | Phase::RemovingTempOnOpen { .. }
            | Phase::SnapshotFailureClosing { .. }
            | Phase::OpenFailureClosing { .. } => false,
        },
    }
}

fn begin_batch(store: &mut Store, dir: Dir, phase: Phase, step: &mut Step<'_>) -> State {
    match phase.ready() {
        Some(log) => store.start_batch(dir, log, &step.env.limits, step.below),
        None => dir.at(phase),
    }
}

fn commit_disk(store: &mut Store, dir: Dir, phase: Phase, owner: Token, ops: Box<[Op]>, step: &mut Step<'_>) -> State {
    if !available(&dir, &phase) || dir.close_owner.is_some() {
        step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return dir.at(phase);
    }
    let Step { env, above, below: _ } = step;
    if store.queue.room() == 0 {
        above.push(Event::Refused { owner, refusal: Refusal::Busy });
        return dir.at(phase);
    }
    let Some(number) = store.next_number(&phase) else {
        above.push(Event::Refused { owner, refusal: Refusal::Full(Exhausted::Numbers) });
        return dir.at(phase);
    };
    let prepared = match store.logs.prepare(&store.map, ops, &env.limits) {
        Ok(prepared) => prepared,
        Err(refusal) => {
            above.push(Event::Refused { owner, refusal });
            return dir.at(phase);
        }
    };
    let ops = &prepared.ops;
    if let Some(large) = too_large(ops, &env.limits) {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(large) });
        return dir.at(phase);
    }
    let Some(bytes) = frame::encode(number, ops, env.limits.commit) else {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Frame) });
        return dir.at(phase);
    };
    let projected = match store.admitted.check(&store.map, ops, &env.limits) {
        Ok(projected) => projected,
        Err(refusal) => {
            above.push(Event::Refused { owner, refusal });
            return dir.at(phase);
        }
    };
    let total = match store.queued_bytes.checked_add(skein_lib::len_u64(bytes.len())) {
        Some(total) => total.checked_add(prepared.bytes),
        None => None,
    };
    if match total {
        Some(total) => total > env.limits.queued_bytes,
        None => true,
    } {
        above.push(Event::Refused { owner, refusal: Refusal::Busy });
        return dir.at(phase);
    }
    store.logs.reserve(&prepared, number);
    store.admitted.reserve(ops, projected, number);
    store.queued_bytes = total.expect("checked queue bytes");
    store.queue.push(Pending {
        owner,
        number,
        ops: prepared.ops,
        frame: bytes,
        appends: prepared.appends,
        drops: prepared.drops,
    });
    begin_batch(store, dir, phase, step)
}

#[expect(clippy::manual_map, reason = "the subset uses explicit Option arms for a copy of at most Limits::value bytes")]
fn get(store: &Store, owner: Token, key: Box<[u8]>, available: bool, step: &mut Step<'_>) {
    let Step { env, above, below: _ } = step;
    if key.len() > usize_of(env.limits.key) {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Key) });
        return;
    }
    if !available {
        above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return;
    }
    let value = match store.map.get(&key) {
        Some(value) => Some(Box::from(value)),
        None => None,
    };
    above.push(Event::Got { owner, value });
}

fn load(store: &Store, owner: Token, range: Range, max: Page, available: bool, step: &mut Step<'_>) {
    let Step { env, above, below: _ } = step;
    if !available {
        above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return;
    }
    if max.rows == 0 || max.bytes == 0 || max.rows > env.limits.page.rows || max.bytes > env.limits.page.bytes {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Page) });
        return;
    }
    if range.start.len() > usize_of(env.limits.key)
        || match &range.end {
            Some(end) => end.len() > usize_of(env.limits.key),
            None => false,
        }
    {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Key) });
        return;
    }
    if let Some(end) = &range.end
        && end.as_ref() < range.start.as_ref()
    {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Range) });
        return;
    }
    match store.map.page(&range, max) {
        Ok(page) => above.push(Event::Loaded { owner, rows: page.rows, next: page.next }),
        Err(refusal) => above.push(Event::Refused { owner, refusal }),
    }
}

fn close_requested(store: &mut Store, mut dir: Dir, phase: Phase, owner: Token, step: &mut Step<'_>) -> State {
    if dir.close_owner.is_some() {
        step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return dir.at(phase);
    }
    dir.close_owner = Some(owner);
    if store.hold.placed() {
        store.hold = Hold::None;
    }
    match phase.ready() {
        Some(log) => follow_ready(store, dir, log, step),
        None => dir.at(phase),
    }
}

fn too_large(ops: &[Op], limits: &Limits) -> Option<Large> {
    if ops.len() > usize_of(limits.ops) {
        return Some(Large::Ops);
    }
    for op in ops {
        if op.key().len() > usize_of(limits.key) {
            return Some(Large::Key);
        }
        match op {
            Op::Put { value, .. } if value.len() > usize_of(limits.value) => {
                return Some(Large::Value);
            }
            Op::Put { .. } | Op::Erase { .. } => {}
            Op::Append { .. } | Op::Drop { .. } => unreachable!("payload admission translates to extent rows"),
        }
    }
    match frame::encoded_len(ops) {
        Some(size) if size <= usize_of(limits.commit) => None,
        Some(..) | None => Some(Large::Frame),
    }
}

fn commit_memory(store: &mut Store, limits: &Limits, owner: Token, ops: Box<[Op]>, above: &mut Queue<Event>) {
    let Some(number) = store.last.checked_add(1) else {
        above.push(Event::Refused { owner, refusal: Refusal::Full(Exhausted::Numbers) });
        return;
    };
    let prepared = match store.logs.prepare(&store.map, ops, limits) {
        Ok(prepared) => prepared,
        Err(refusal) => {
            above.push(Event::Refused { owner, refusal });
            return;
        }
    };
    let ops = &prepared.ops;
    if let Some(large) = too_large(ops, limits) {
        above.push(Event::Refused { owner, refusal: Refusal::TooLarge(large) });
        return;
    }
    match store.map.check(ops, limits) {
        Ok(used) => {
            store.logs.apply_memory(&prepared.appends, &prepared.drops);
            store.map.apply(ops, used, store.rule.as_deref(), true);
            store.last = number;
            above.push(Event::Committed { owner, number });
        }
        Err(refusal) => above.push(Event::Refused { owner, refusal }),
    }
}

/// One terminal event from the file layer.
#[expect(clippy::too_many_lines, reason = "the total table lists each phase and its possible file answers")]
pub fn up(
    store: &mut Store,
    env: &Env<Limits>,
    event: file::Event,
    above: &mut Queue<Event>,
    below: &mut Queue<file::Request>,
) {
    assert!(event.owner() == IO_OWNER, "the store receives only its own file events");
    let event = done(event);
    let state = mem::replace(&mut store.state, State::Closed);
    let mut step = Step { env, above, below };
    store.state = match state {
        State::Closed | State::Memory => unreachable!("no file request is outstanding"),
        State::Open { dir, phase } => match phase {
            Phase::Payload { mut task, resume } => {
                task.finished(store, dir.root, event, &mut step);
                continue_payload(store, dir, *task, resume, &mut step)
            }
            Phase::Listing => match event {
                Done::Listed { entries } => listed(store, dir, entries, &mut step),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Opened { .. } | Done::Read { .. } | Done::Finished => wrong_answer(),
            },
            Phase::RemovingTempOnOpen { snapshot } => match event {
                Done::Finished => store.start_recovery(dir, snapshot, &mut step),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::OpeningSnapshot => match event {
                Done::Opened { file, len } => snapshot_opened(store, dir, file, len, &mut step),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Read { .. } | Done::Finished => wrong_answer(),
            },
            Phase::ReadingSnapshot { file, len, at, reader } => match event {
                Done::Read { bytes } => snapshot_read(store, dir, ReadAt { file, len, at }, reader, bytes, &mut step),
                Done::Failed { .. } => open_failed_file(store, dir, file, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Finished => wrong_answer(),
            },
            Phase::ClosingSnapshot { next } | Phase::ClosingRecovered { next } => match event {
                Done::Finished => store.next_log(dir, next, &mut step),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::OpeningLog { name, next } => match event {
                Done::Opened { file, len } => log_opened(store, dir, name, next, file, len, &mut step),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Read { .. } | Done::Finished => wrong_answer(),
            },
            Phase::ReadingLog { file, len, at, bytes, next } => match event {
                Done::Read { bytes: read } => {
                    log_read(store, dir, ReadAt { file, len, at }, bytes, next, read, &mut step)
                }
                Done::Failed { .. } => open_failed_file(store, dir, file, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Finished => wrong_answer(),
            },
            Phase::RemovingTail { name } => match event {
                Done::Finished => create_segment(dir, name, step.below),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::Creating { name } => match event {
                Done::Opened { file, .. } => segment_created(dir, name, file, step.below),
                Done::Failed { .. } => open_failed(store, dir, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Read { .. } | Done::Finished => wrong_answer(),
            },
            Phase::Announcing { file } => match event {
                Done::Finished => segment_announced(store, dir, file, &mut step),
                Done::Failed { .. } => open_failed_file(store, dir, file, Failure::Io, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::Writing { log, batch } => match event {
                Done::Finished => batch_written(dir, log, batch, step.below),
                Done::Failed { .. } => commits_failed(store, dir, Some(log.file), batch, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::Syncing { log, batch } => match event {
                Done::Finished => batch_synced(store, dir, log, batch, &mut step),
                Done::Failed { .. } => commits_failed(store, dir, Some(log.file), batch, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::Closing => match event {
                Done::Finished | Done::Failed { .. } => closed(dir, step.above),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::RecoveryClosing => match event {
                Done::Finished | Done::Failed { .. } => recovery_closed(store, dir, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::RolloverClosing => match event {
                Done::Finished => rollover_closed(store, dir, &mut step),
                Done::Failed { .. } => commits_failed(store, dir, None, Queue::with_capacity(0), &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::SnapshotFailureClosing { log } => match event {
                Done::Finished | Done::Failed { .. } => {
                    commits_failed(store, dir, Some(log.file), Queue::with_capacity(0), &mut step)
                }
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::OpenFailureClosing { failure } => match event {
                Done::Finished | Done::Failed { .. } => open_failed(store, dir, failure, &mut step),
                Done::Listed { .. } | Done::Opened { .. } | Done::Read { .. } => wrong_answer(),
            },
            Phase::Ready { .. } => unreachable!("no file request is outstanding"),
            Phase::SnapIo { log } => match event {
                Done::Finished => compaction::finished(store, dir, log, &mut step),
                Done::Opened { file, .. } => compaction::opened(store, dir, log, file, &mut step),
                Done::Failed { error } => compaction::failed(store, dir, log, error, &mut step),
                Done::Listed { .. } | Done::Read { .. } => {
                    unreachable!("snapshot replacement never lists or reads a file")
                }
            },
        },
    };
}

/// A file answer `up` has no cell for: at most one request is outstanding, so the phase knows it.
fn wrong_answer() -> ! {
    unreachable!("the file answer must match this phase's request")
}

fn listed(store: &mut Store, mut dir: Dir, entries: Box<[file::Entry]>, step: &mut Step<'_>) -> State {
    dir.segments.clear();
    let mut snapshot = false;
    let mut temp = false;
    for entry in entries {
        if entry.name.as_ref() == b"snapshot" {
            snapshot = true;
        }
        if entry.name.as_ref() == b"snapshot.tmp" {
            temp = true;
        }
        if log_number(&entry.name).is_some() {
            dir.segments.push(entry.name);
        }
    }
    dir.segments.sort_unstable();
    if temp {
        step.below.push(file::Request::Remove {
            owner: IO_OWNER,
            root: dir.root,
            name: Box::from(&b"snapshot.tmp"[..]),
            directory: false,
        });
        dir.at(Phase::RemovingTempOnOpen { snapshot })
    } else {
        store.start_recovery(dir, snapshot, step)
    }
}

struct ReadAt {
    file: Token,
    len: u64,
    at: u64,
}

fn snapshot_opened(store: &mut Store, dir: Dir, file: Token, len: u64, step: &mut Step<'_>) -> State {
    if len == 0 {
        return open_failed_file(store, dir, file, Failure::Corrupt, step);
    }
    let cap = step.env.limits.budget.saturating_mul(2).saturating_add(1024);
    if len > cap {
        return open_failed_file(store, dir, file, Failure::Full, step);
    }
    read_next(file, len, 0, step);
    dir.at(Phase::ReadingSnapshot { file, len, at: 0, reader: snapshot::Reader::new() })
}

fn snapshot_read(
    store: &mut Store,
    mut dir: Dir,
    source: ReadAt,
    mut reader: snapshot::Reader,
    read: Box<[u8]>,
    step: &mut Step<'_>,
) -> State {
    let ReadAt { file, len, .. } = source;
    let Some(end) = read_end(&source, &read) else {
        return open_failed_file(store, dir, file, Failure::Corrupt, step);
    };
    if let Err(failure) = store.apply_snapshot(&mut reader, &read, &step.env.limits) {
        return open_failed_file(store, dir, file, failure, step);
    }
    if end < len {
        read_next(file, len, end, step);
        dir.at(Phase::ReadingSnapshot { file, len, at: end, reader })
    } else {
        let Some(start) = reader.finish() else {
            return open_failed_file(store, dir, file, Failure::Corrupt, step);
        };
        dir.snapshot_start = Some(start);
        let mut next = dir.segments.len();
        for (index, name) in dir.segments.iter().enumerate() {
            match log_number(name) {
                Some(number) if number >= start => {
                    next = index;
                    break;
                }
                Some(_) | None => {}
            }
        }
        step.below.push(file::Request::Close { owner: IO_OWNER, file });
        dir.at(Phase::ClosingSnapshot { next })
    }
}

#[expect(clippy::disallowed_types, reason = "the recovery frame buffer grows only to Limits::commit plus one read")]
fn log_opened(
    store: &mut Store,
    dir: Dir,
    name: Box<[u8]>,
    next: usize,
    file: Token,
    len: u64,
    step: &mut Step<'_>,
) -> State {
    let cap = step.env.limits.segment.saturating_add(step.env.limits.queued_bytes);
    if len > cap {
        return open_failed_file(store, dir, file, Failure::Full, step);
    }
    let first = log_number(&name).expect("an opened log has a numbered name");
    if len != 0 {
        let Some(number) = store.last.checked_add(1) else {
            return open_failed_file(store, dir, file, Failure::Corrupt, step);
        };
        if first != number {
            return log_damaged(store, dir, file, step.below);
        }
    }
    if len == 0 {
        step.below.push(file::Request::Close { owner: IO_OWNER, file });
        dir.at(Phase::ClosingRecovered { next })
    } else {
        read_next(file, len, 0, step);
        dir.at(Phase::ReadingLog { file, len, at: 0, bytes: Vec::new(), next })
    }
}

#[expect(clippy::disallowed_types, reason = "replay retains at most Limits::commit plus one read")]
fn log_read(
    store: &mut Store,
    mut dir: Dir,
    source: ReadAt,
    mut bytes: Vec<u8>,
    next: usize,
    read: Box<[u8]>,
    step: &mut Step<'_>,
) -> State {
    let ReadAt { file, len, .. } = source;
    let Some(end) = read_end(&source, &read) else {
        return open_failed_file(store, dir, file, Failure::Corrupt, step);
    };
    bytes.reserve_exact(read.len());
    bytes.extend_from_slice(&read);
    match store.replay(&mut dir, &mut bytes, &step.env.limits) {
        Err(failure) => return open_failed_file(store, dir, file, failure, step),
        Ok(false) => return log_damaged(store, dir, file, step.below),
        Ok(true) => {}
    }
    if end < len {
        read_next(file, len, end, step);
        dir.at(Phase::ReadingLog { file, len, at: end, bytes, next })
    } else if bytes.is_empty() {
        step.below.push(file::Request::Close { owner: IO_OWNER, file });
        dir.at(Phase::ClosingRecovered { next })
    } else {
        log_damaged(store, dir, file, step.below)
    }
}

fn log_damaged(store: &mut Store, dir: Dir, file: Token, below: &mut Queue<file::Request>) -> State {
    store.repair = Repair::Required;
    let next = dir.segments.len();
    below.push(file::Request::Close { owner: IO_OWNER, file });
    dir.at(Phase::ClosingRecovered { next })
}

fn create_segment(dir: Dir, name: Box<[u8]>, below: &mut Queue<file::Request>) -> State {
    below.push(file::Request::Create { owner: IO_OWNER, root: dir.root, name: name.clone(), mode: 0o600 });
    dir.at(Phase::Creating { name })
}

fn segment_created(mut dir: Dir, name: Box<[u8]>, file: Token, below: &mut Queue<file::Request>) -> State {
    dir.segments.push(name);
    below.push(file::Request::SyncDirectory { owner: IO_OWNER, root: dir.root });
    dir.at(Phase::Announcing { file })
}

fn segment_announced(store: &mut Store, mut dir: Dir, file: Token, step: &mut Step<'_>) -> State {
    dir.compaction = dir.compaction.announced(&mut dir.log_bytes, &mut store.map.census);
    match store.repair {
        Repair::Clean => announce_recovered(&mut dir, store.last, step.above),
        Repair::Required => {}
    }
    let first = store.last.checked_add(1).expect("commit number did not overflow");
    follow_ready(store, dir, Log { file, first, offset: 0 }, step)
}

fn batch_written(dir: Dir, log: Log, batch: Queue<Pending>, below: &mut Queue<file::Request>) -> State {
    below.push(file::Request::Sync { owner: IO_OWNER, file: log.file });
    dir.at(Phase::Syncing { log, batch })
}

fn batch_synced(
    store: &mut Store,
    mut dir: Dir,
    mut log: Log,
    mut batch: Queue<Pending>,
    step: &mut Step<'_>,
) -> State {
    let mut bytes: u64 = 0;
    for _ in 0..batch.len() {
        let pending = batch.pop().expect("the batch has its initial length");
        let used = store.map.check(&pending.ops, &step.env.limits).expect("a queued commit passed admission");
        store.map.apply(&pending.ops, used, store.rule.as_deref(), true);
        store.admitted.applied(&pending.ops, pending.number);
        store.logs.applied(&pending.appends, &pending.drops, pending.number);
        for &log in &pending.drops {
            if !store.defer_drop(log) {
                store.drops.push(log);
            }
        }
        store.last = pending.number;
        bytes = bytes.checked_add(skein_lib::len_u64(pending.frame.len())).expect("batch size fits u64");
        step.above.push(Event::Committed { owner: pending.owner, number: pending.number });
    }
    log.offset = log.offset.checked_add(bytes).expect("segment offset fits u64");
    dir.log_bytes = dir.log_bytes.checked_add(bytes).expect("log bytes fit u64");
    follow_ready(store, dir, log, step)
}

fn follow_ready(store: &mut Store, mut dir: Dir, log: Log, step: &mut Step<'_>) -> State {
    dir.answer_snapshot(step.above);
    place_hold(store, &dir, Some(log), false, step.above);
    if !store.hold.placed() && dir.compaction.is_idle() && !store.held_drops.is_empty() {
        let mut drops = Queue::uncapped();
        for _ in 0..store.held_drops.len() {
            let log = store.held_drops.pop().expect("initial held removal count");
            // A later append may have given this name a live extent again.
            if store.logs.extent(&store.map, log) == 0 {
                drops.push(log);
            }
        }
        if !drops.is_empty() {
            return start_payload(store, dir, payload::Task::drops(drops), Resume::Ready { log }, step);
        }
    }
    if let Some(read) = store.reads.pop() {
        start_payload(store, dir, payload::Task::read(read), Resume::Ready { log }, step)
    } else if !store.drops.is_empty() && store.held_drops.is_empty() {
        let drops = mem::replace(&mut store.drops, Queue::uncapped());
        start_payload(store, dir, payload::Task::drops(drops), Resume::Ready { log }, step)
    } else if dir.compaction.is_idle() && dir.snapshot_ask.is_some() {
        compaction::start(store.last, dir, log, step.below)
    } else if !store.queue.is_empty() {
        store.start_batch(dir, log, &step.env.limits, step.below)
    } else if dir.close_owner.is_some() && dir.compaction.is_idle() && store.held_drops.is_empty() {
        close_payload(store, dir, Resume::Closing { log }, step)
    } else {
        dir.at(Phase::Ready { log })
    }
}

fn closed(mut dir: Dir, above: &mut Queue<Event>) -> State {
    if let Some(owner) = dir.close_owner.take() {
        above.push(Event::Closed { owner });
    }
    State::Closed
}

fn recovery_closed(store: &mut Store, mut dir: Dir, step: &mut Step<'_>) -> State {
    match mem::replace(&mut dir.compaction, Compaction::Idle).file() {
        Some(file) => {
            step.below.push(file::Request::Close { owner: IO_OWNER, file });
            dir.at(Phase::RecoveryClosing)
        }
        None => close_payload(store, dir, Resume::Repair, step),
    }
}

fn rollover_closed(store: &mut Store, dir: Dir, step: &mut Step<'_>) -> State {
    let next = store.last.checked_add(1).expect("commit number did not overflow");
    create_segment(dir, segment_name(next), step.below)
}

fn commits_failed(
    store: &mut Store,
    mut dir: Dir,
    file: Option<Token>,
    mut batch: Queue<Pending>,
    step: &mut Step<'_>,
) -> State {
    store.repair = Repair::Required;
    store.end_hold(step.above);
    dir.fail_snapshot(step.above);
    dir.serving = match dir.serving {
        Serving::Yes | Serving::Recovering => Serving::Recovering,
        state @ Serving::Opening { .. } => state,
    };
    for _ in 0..batch.len() {
        let pending = batch.pop().expect("the batch has its initial length");
        step.above.push(Event::Failed { owner: pending.owner, number: pending.number });
    }
    for _ in 0..store.queue.len() {
        let pending = store.queue.pop().expect("the queue has its initial length");
        step.above.push(Event::Failed { owner: pending.owner, number: pending.number });
    }
    store.queued_bytes = 0;
    store.admitted.clear();
    store.logs.discard();
    store.drops.clear();
    for _ in 0..store.reads.len() {
        let read = store.reads.pop().expect("queued read");
        step.above.push(read.unread());
    }
    if let Some(file) = file {
        step.below.push(file::Request::Close { owner: IO_OWNER, file });
        dir.at(Phase::RecoveryClosing)
    } else {
        recovery_closed(store, dir, step)
    }
}

fn announce_recovered(dir: &mut Dir, last: u64, above: &mut Queue<Event>) {
    match mem::replace(&mut dir.serving, Serving::Yes) {
        Serving::Opening { owner } => above.push(Event::Opened { owner, last }),
        Serving::Recovering => above.push(Event::Recovered { last }),
        Serving::Yes => {}
    }
}

fn open_failed(store: &mut Store, mut dir: Dir, failure: Failure, step: &mut Step<'_>) -> State {
    store.end_hold(step.above);
    dir.fail_snapshot(step.above);
    if let Some(file) = mem::replace(&mut dir.compaction, Compaction::Idle).file() {
        return open_failed_file(store, dir, file, failure, step);
    }
    if !store.cache.is_empty() {
        return close_payload(store, dir, Resume::OpenFailed { failure }, step);
    }
    match dir.serving {
        Serving::Opening { owner } => step.above.push(Event::OpenFailed { owner, failure }),
        Serving::Recovering => step.above.push(Event::RecoveryFailed { failure }),
        Serving::Yes => {}
    }
    if let Some(owner) = dir.close_owner.take() {
        step.above.push(Event::Closed { owner });
    }
    State::Closed
}

fn open_failed_file(store: &mut Store, dir: Dir, file: Token, failure: Failure, step: &mut Step<'_>) -> State {
    store.end_hold(step.above);
    step.below.push(file::Request::Close { owner: IO_OWNER, file });
    dir.at(Phase::OpenFailureClosing { failure })
}

/// Whether `fire` has one chunk or one replacement step ready to do.
#[must_use]
pub fn is_ready(store: &Store, limits: &Limits) -> bool {
    match &store.state {
        State::Closed | State::Memory => false,
        State::Open { dir, phase } => match phase.ready() {
            Some(_) => {
                dir.compaction.runnable(store.hold.placed())
                    || (dir.compaction.is_idle()
                        && !store.hold.placed()
                        && dir.log_bytes >= limits.snapshot_bound(store.map.live()))
                    || dir.close_owner.is_some()
            }
            None => false,
        },
    }
}

/// Writes one snapshot chunk or advances its replacement sequence.
pub fn fire(store: &mut Store, env: &Env<Limits>, _above: &mut Queue<Event>, below: &mut Queue<file::Request>) {
    let state = mem::replace(&mut store.state, State::Closed);
    store.state = match state {
        state @ (State::Closed | State::Memory) => state,
        State::Open { dir, phase } => match phase.ready() {
            Some(log) => compaction::fire_ready(dir, log, store, env, below),
            None => dir.at(phase),
        },
    };
}

fn start_payload(store: &mut Store, dir: Dir, mut task: payload::Task, resume: Resume, step: &mut Step<'_>) -> State {
    if task.advance(store, dir.root, step) {
        dir.at(Phase::Payload { task: Box::new(task), resume })
    } else {
        payload_done(store, dir, task, resume, step)
    }
}
fn continue_payload(
    store: &mut Store,
    mut dir: Dir,
    mut task: payload::Task,
    resume: Resume,
    step: &mut Step<'_>,
) -> State {
    if task.failed() && task.answer.is_none() {
        store.end_hold(step.above);
        match &resume {
            Resume::Batch { .. } | Resume::Ready { .. } => dir.serving = Serving::Recovering,
            Resume::Recovery | Resume::Closing { .. } | Resume::Repair | Resume::OpenFailed { .. } => {}
        }
    }
    if task.outstanding() || task.advance(store, dir.root, step) {
        dir.at(Phase::Payload { task: Box::new(task), resume })
    } else {
        payload_done(store, dir, task, resume, step)
    }
}
fn payload_done(store: &mut Store, dir: Dir, mut task: payload::Task, resume: Resume, step: &mut Step<'_>) -> State {
    let reading = task.answer.is_some();
    if let Some(answer) = task.answer.take() {
        step.above.push(answer);
    }
    match resume {
        Resume::Batch { log, batch } => {
            if task.failed() {
                commits_failed(store, dir, Some(log.file), batch, step)
            } else {
                write_batch(dir, log, batch, step.below)
            }
        }
        Resume::Ready { log } => {
            if task.failed() && !reading {
                commits_failed(store, dir, Some(log.file), Queue::uncapped(), step)
            } else {
                follow_ready(store, dir, log, step)
            }
        }
        Resume::Recovery => {
            if task.failed() {
                open_failed(store, dir, Failure::Io, step)
            } else {
                store.finish_recovery(dir, step)
            }
        }
        Resume::Closing { log } => {
            step.below.push(file::Request::Close { owner: IO_OWNER, file: log.file });
            dir.at(Phase::Closing)
        }
        Resume::Repair => store.recover(dir, step),
        Resume::OpenFailed { failure } => open_failed(store, dir, failure, step),
    }
}
fn write_batch(dir: Dir, log: Log, batch: Queue<Pending>, below: &mut Queue<file::Request>) -> State {
    let mut total = 0_usize;
    for pending in &batch {
        total = total.checked_add(pending.frame.len()).expect("admitted batch fits usize");
    }
    let mut bytes = skein_lib::Writer::new(total);
    for pending in &batch {
        bytes.put(&pending.frame).expect("sized commit batch");
    }
    below.push(file::Request::WriteAt { owner: IO_OWNER, file: log.file, offset: log.offset, bytes: bytes.finish() });
    dir.at(Phase::Writing { log, batch })
}
#[expect(clippy::too_many_arguments, reason = "ReadLog's boundary fields are validated together at admission")]
fn read_requested(
    store: &mut Store,
    state: State,
    owner: Token,
    log: u64,
    at: u64,
    direction: Direction,
    max: u32,
    rows: u32,
    step: &mut Step<'_>,
) -> State {
    let usable = match &state {
        State::Closed => false,
        State::Memory => true,
        State::Open { dir, phase } => available(dir, phase) && dir.close_owner.is_none(),
    };
    if !usable {
        step.above.push(Event::Refused { owner, refusal: Refusal::Unavailable });
        return state;
    }
    if max == 0 || max > step.env.limits.page.bytes || rows == 0 {
        step.above.push(Event::Refused { owner, refusal: Refusal::TooLarge(Large::Page) });
        return state;
    }
    let read = Read::new(owner, log, at, direction, max, rows, store.logs.extent(&store.map, log));
    if read.finished() {
        step.above.push(read.answer());
        return state;
    }
    if read.header().is_none() {
        step.above.push(read.unread());
        return state;
    }
    match state {
        State::Closed => unreachable!("unavailable read refused"),
        State::Memory => {
            store.logs.read_memory(read, step.above);
            State::Memory
        }
        State::Open { dir, phase } => {
            store.reads.push(read);
            match phase.ready() {
                Some(log) => follow_ready(store, dir, log, step),
                None => dir.at(phase),
            }
        }
    }
}

fn close_payload(store: &mut Store, dir: Dir, resume: Resume, step: &mut Step<'_>) -> State {
    let task = payload::Task::close(&mut store.cache);
    start_payload(store, dir, task, resume, step)
}

fn close_ready(store: &mut Store, dir: Dir, log: Log, env: &Env<Limits>, below: &mut Queue<file::Request>) -> State {
    let mut above = Queue::uncapped();
    let mut step = Step { env, above: &mut above, below };
    close_payload(store, dir, Resume::Closing { log }, &mut step)
}
