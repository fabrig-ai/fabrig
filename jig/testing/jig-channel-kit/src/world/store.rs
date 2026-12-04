//! Durability observations from real file completions, independent of the service.
pub mod logs;
mod snapshots;
#[cfg(test)]
mod tests;

use jig_domain_core as core;
use jig_protocol_store::core_v6::Record as _;
use jig_protocol_store::{codec, keys, transcripts};
use jig_test_domain as root;
use skein_io::kernel::{Complete, Done, Fd, Op};
use skein_lib::Reader;
use std::collections::{BTreeMap, VecDeque};

// The output-log namespace (jig/docs/design/protocol/store/output.md, 1).
const OUTPUT_BASE: u64 = 1 << 63;

#[derive(Debug)]
pub struct Commit {
    pub number: u64,
    pub writes: Vec<root::Write>,
    log_ends: BTreeMap<u64, Option<u64>>,
}
#[derive(Default)]
pub struct Store {
    pub rows: BTreeMap<root::Key, root::Record>,
    pub pending: VecDeque<Commit>,
    pub applied: u64,
    pub recovered: std::collections::BTreeSet<u64>,
    files: BTreeMap<Vec<u8>, Vec<u8>>,
    lengths: BTreeMap<u64, u64>,
    log_lengths: BTreeMap<u64, u64>,
    settled_prefix: u64,
}
#[derive(Debug)]
pub enum Observed {
    Bytes { path: Vec<u8>, at: usize, bytes: Vec<u8> },
    Sync(Vec<u8>),
    Recovered(Vec<u8>),
    Snapshot(Vec<u8>),
    Pending(Vec<u8>),
}
#[derive(Default)]
pub struct Capture {
    names: BTreeMap<i32, Vec<u8>>,
    pub events: Vec<Observed>,
}
impl Capture {
    pub fn root(&mut self, fd: Fd) {
        self.names.insert(fd.raw(), Vec::new());
    }
    fn path(&self, fd: Fd) -> Option<&[u8]> {
        self.names.get(&fd.raw()).map(Vec::as_slice)
    }
    pub fn complete(&mut self, complete: &Complete) {
        match (&complete.kind, &complete.result) {
            (Op::Open { root, path, .. }, Ok(Done::Fd(fd))) => {
                let Some(parent) = self.path(*root) else { return };
                let mut name = parent.to_vec();
                if !name.is_empty() {
                    name.push(b'/');
                }
                if path.as_ref() != b"." {
                    name.extend_from_slice(path);
                }
                self.names.insert(fd.raw(), name);
            }
            (Op::Write { fd, bytes, from, at }, Ok(Done::Count(count))) => {
                if let Some(path) = self.path(*fd) {
                    let from = *from as usize;
                    self.events.push(Observed::Bytes {
                        path: path.to_vec(),
                        at: usize::try_from(*at).expect("fixture file offset"),
                        bytes: bytes[from..from + *count as usize].to_vec(),
                    });
                }
            }
            (Op::Read { fd, buf, at }, Ok(Done::Count(count))) => {
                if let Some(path) = self.path(*fd).map(<[u8]>::to_vec) {
                    self.events.push(Observed::Bytes {
                        path: path.clone(),
                        at: usize::try_from(*at).expect("fixture file offset"),
                        bytes: buf[..*count as usize].to_vec(),
                    });
                    if is_log(&path) {
                        self.events.push(Observed::Recovered(path.clone()));
                    } else if store_file(&path) == Some(b"snapshot".as_slice()) {
                        self.events.push(Observed::Snapshot(path.clone()));
                    }
                }
            }
            (Op::Sync { fd }, Ok(Done::Nothing)) => {
                if let Some(path) = self.path(*fd) {
                    self.events.push(Observed::Sync(path.to_vec()));
                }
            }
            (Op::Close { fd }, _) => {
                self.names.remove(&fd.raw());
            }
            _ => {}
        }
    }
    pub fn pending(&mut self, op: &Op) -> bool {
        if let Op::Write { fd, bytes, from: 0, .. } = op
            && self.path(*fd).is_some_and(is_log)
        {
            let frames = frames(bytes, 0);
            let turn = frames.iter().any(|(_, ops)| {
                ops.iter().any(|op| match op {
                    skein_kv::Op::Put { key, .. } => {
                        matches!(keys::decode_own(key), Some(keys::Own::Transcript { .. } | keys::Own::TurnLog { .. }))
                    }
                    skein_kv::Op::Erase { .. } | skein_kv::Op::Append { .. } | skein_kv::Op::Drop { .. } => false,
                })
            });
            self.events.push(Observed::Pending(bytes.to_vec()));
            return turn;
        }
        false
    }
    pub fn corrupt_transcript(&self, op: &mut Op, limits: &codec::View) {
        if let Op::Write { fd, bytes, from: 0, .. } = op
            && self.path(*fd).is_some_and(|path| store_file(path).is_some_and(|name| name.starts_with(b"logs/")))
        {
            if let Some(corrupt) = logs::corrupt(bytes, limits) {
                *bytes = corrupt;
            }
            return;
        }
        if let Op::Write { fd, bytes, from: 0, .. } = op
            && self.path(*fd).is_some_and(|path| {
                path.starts_with(b"transcripts/") && path.len() == 45 && path.get(28) == Some(&b'/')
            })
            && let Ok(mut turn) = transcripts::frame::decode(bytes, limits)
            && let Some(body) = turn.transcript.get_mut(2..)
        {
            body.fill(0xff);
            *bytes = transcripts::frame::encode(&turn, limits).expect("same turn bounds");
        }
    }
}
impl Store {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Rebuild the durable receipt view from recovery reads, retaining transcript bytes.
    pub fn recovering(&mut self) {
        self.rows.clear();
        self.applied = 0;
        self.lengths.clear();
        self.log_lengths.clear();
        self.files.retain(|path, _| store_file(path).is_none());
        self.crash();
    }
    /// Read the drained engine's rows afresh without reporting old commits as new receipts.
    pub(crate) fn recovering_settled(&mut self) {
        self.settled_prefix = self.applied;
        self.recovering();
    }
    pub(crate) fn settled_prefix_recovered(&self) -> bool {
        self.recovered.contains(&self.settled_prefix)
    }
    pub fn crash(&mut self) {
        self.pending.clear();
        self.recovered.clear();
    }
    pub fn observe(
        &mut self,
        events: &mut Vec<Observed>,
        limits: &codec::View,
        names: &[core::settings::ModelName],
        connector: &jig_test_connector::Limits,
    ) -> Vec<Commit> {
        self.check(events, limits, names, connector).unwrap_or_else(|why| panic!("{why}"))
    }
    pub fn check(
        &mut self,
        events: &mut Vec<Observed>,
        limits: &codec::View,
        names: &[core::settings::ModelName],
        connector: &jig_test_connector::Limits,
    ) -> Result<Vec<Commit>, String> {
        let mut committed = Vec::new();
        for event in events.drain(..) {
            match event {
                Observed::Bytes { path, at, bytes } => {
                    let file = self.files.entry(logs::path(&path).unwrap_or(path)).or_default();
                    file.resize(file.len().max(at + bytes.len()), 0);
                    file[at..at + bytes.len()].copy_from_slice(&bytes);
                }
                Observed::Pending(bytes) => {
                    self.pending = check_frames(&bytes, self.applied)?
                        .into_iter()
                        .filter(|(number, _)| *number > self.applied)
                        .map(|(number, ops)| self.commit(number, &ops, limits, names, connector))
                        .collect::<Result<_, _>>()?;
                }
                Observed::Recovered(path) if is_log(&path) => {
                    if let Some(bytes) = self.files.get(&path) {
                        self.recovered.extend(check_frames(bytes, 0)?.into_iter().map(|(number, _)| number));
                    }
                    let replayed = self.durable(&path, limits, names, connector)?;
                    committed.extend(replayed.into_iter().filter(|commit| commit.number > self.settled_prefix));
                }
                Observed::Snapshot(path) => {
                    if let Some(bytes) = self.files.get(&path)
                        && let Some((number, ops)) = snapshots::read(bytes)
                        && self.applied < number
                    {
                        let commit = self.commit(number, &ops, limits, names, connector)?;
                        self.apply(&commit, limits)?;
                        self.recovered.extend(1..=number);
                        if number > self.settled_prefix {
                            committed.push(commit);
                        }
                    }
                }
                Observed::Sync(path) if is_log(&path) => {
                    if self.applied < self.settled_prefix {
                        return Err(String::from(
                            "the drained prefix is read back before the restarted engine commits",
                        ));
                    }
                    committed.extend(self.durable(&path, limits, names, connector)?);
                }
                Observed::Sync(_) | Observed::Recovered(_) => {}
            }
        }
        Ok(committed)
    }
    fn durable(
        &mut self,
        path: &[u8],
        limits: &codec::View,
        names: &[core::settings::ModelName],
        connector: &jig_test_connector::Limits,
    ) -> Result<Vec<Commit>, String> {
        let mut committed = Vec::new();
        let Some(bytes) = self.files.get(path) else { return Ok(committed) };
        let frames = check_frames(bytes, self.applied)?;
        for (number, ops) in frames {
            if number <= self.applied {
                continue;
            }
            let commit = self.commit(number, &ops, limits, names, connector)?;
            self.apply(&commit, limits)?;
            self.pending.retain(|pending| pending.number > number);
            committed.push(commit);
        }
        Ok(committed)
    }
    fn apply(&mut self, commit: &Commit, limits: &codec::View) -> Result<(), String> {
        for write in &commit.writes {
            match write {
                root::Write::DropTranscript { task } => {
                    self.lengths.remove(task);
                    self.rows.retain(|key, _| {
                        if let root::Key::Core(core::Key::Core(core::CoreKey::Turn { task: owner, .. })) = key {
                            owner != task
                        } else {
                            true
                        }
                    });
                }
                root::Write::Output { .. } | root::Write::DropHistory { .. } | root::Write::Wires => {}
                root::Write::CopySettingsRevision(number) => {
                    let key =
                        root::Key::Core(core::Key::Core(core::CoreKey::Settings(core::settings::Key::Held(*number))));
                    let root::Record::Core(core::Record::Core(core::CoreRecord::Settings(
                        core::settings::Record::Revision { revision, .. },
                    ))) = self.rows.get(&key).ok_or("held settings revision")?.clone()
                    else {
                        return Err(String::from("revision row"));
                    };
                    let row = root::Record::Core(core::Record::Core(core::CoreRecord::Settings(
                        core::settings::Record::Revision { history: true, revision },
                    )));
                    self.rows.insert(row.key(), row);
                }
                root::Write::Save(row) => {
                    self.rows.insert(row.key(), row.clone());
                    if let root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn))) = row {
                        let len = transcripts::frame::encode(turn, limits).ok_or("observed frame bounds")?.len() as u64;
                        *self.lengths.entry(turn.task).or_default() += len;
                    }
                }
                root::Write::Erase(key) => {
                    self.rows.remove(key);
                }
            }
        }
        for (log, end) in &commit.log_ends {
            match end {
                Some(end) => {
                    self.log_lengths.insert(*log, *end);
                }
                None => {
                    self.log_lengths.remove(log);
                }
            }
        }
        self.applied = commit.number;
        Ok(())
    }
    fn decode(
        &self,
        key: &core::Key,
        value: &[u8],
        ops: &[skein_kv::Op],
        limits: &codec::View,
        names: &[core::settings::ModelName],
    ) -> Option<core::Record> {
        let mut value: Box<[u8]> = Box::from(value);
        // A captured task put carries its registered layout id over this binary's payload.
        if let core::Key::Tasks(_) = key
            && let Some(head) = value.get_mut(..2)
        {
            head.copy_from_slice(&13_u16.to_be_bytes());
        }
        if let Some(record) = codec::decode(key, &value, limits, names) {
            return Some(record);
        }
        let core::Key::Tasks(jig_domain_tasks::Key::Live(task)) = key else { return None };
        let cold_key = core::Key::Tasks(jig_domain_tasks::Key::LiveCold(*task));
        let raw = keys::encode(&cold_key, u32::MAX)?;
        let mut cold = None;
        for op in ops {
            match op {
                skein_kv::Op::Put { key, value } if *key == raw => cold = Some(value.clone()),
                skein_kv::Op::Erase { key } if *key == raw => return None,
                skein_kv::Op::Put { .. }
                | skein_kv::Op::Erase { .. }
                | skein_kv::Op::Append { .. }
                | skein_kv::Op::Drop { .. } => {}
            }
        }
        if cold.is_none() {
            let root::Record::Core(record) = self.rows.get(&root::Key::Core(cold_key))? else { return None };
            cold = codec::encode(record, limits, names);
        }
        let mut cold = cold?;
        cold.get_mut(..2)?.copy_from_slice(&13_u16.to_be_bytes());
        Some(core::Record::Tasks(codec::tasks::decode_live(&value, &cold, &limits.tasks, names).ok()?))
    }

    fn log_writes(
        &self,
        log: u64,
        end: u64,
        limits: &codec::View,
        names: &[core::settings::ModelName],
    ) -> Result<Vec<root::Write>, String> {
        let mut writes = Vec::new();
        let name = format!("logs/{:016x}/{log:016x}", log >> 12).into_bytes();
        let file = self.files.get(&name).ok_or("payload log write precedes map commit")?;
        let mut at = self.log_lengths.get(&log).copied().unwrap_or(0);
        let output_task = log.checked_sub(OUTPUT_BASE);
        let bound = if output_task.is_none() && log % 2 == 1 {
            u32::try_from(
                jig_protocol_store::core_v6::TurnRecord::encoded_bound(&limits.core).ok_or("turn body bound")?,
            )
            .map_err(|why| why.to_string())?
        } else {
            // These are whole frames written by the component, not external input.
            u32::MAX
        };
        while at < end {
            let (length, body) = logs::record(
                file.get(
                    usize::try_from(at).map_err(|why| why.to_string())?
                        ..usize::try_from(end).map_err(|why| why.to_string())?,
                )
                .ok_or("whole log extent")?,
                bound,
            )
            .ok_or("whole payload-log record")?;
            if let Some(task) = output_task {
                let record =
                    codec::core::read_output(&body, limits).map_err(|why| format!("output-log body: {why:?}"))?;
                writes.push(root::Write::Output { task, record });
            } else if log % 2 == 1 {
                let turn = codec::core::read_turn(&body, limits).map_err(|why| format!("turns-log body: {why:?}"))?;
                writes.push(root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Turn(turn)))));
            } else {
                let history = logs::history(&body).ok_or("whole history-log record")?;
                for op in &history {
                    let key = keys::decode(op.key()).ok_or("history key")?;
                    match op {
                        skein_kv::Op::Put { value, .. } => {
                            let row = self.decode(&key, value, &history, limits, names).ok_or("history row decodes")?;
                            writes.push(root::Write::Save(root::Record::Core(row)));
                        }
                        skein_kv::Op::Erase { .. } => writes.push(root::Write::Erase(root::Key::Core(key))),
                        skein_kv::Op::Append { .. } | skein_kv::Op::Drop { .. } => unreachable!("history has rows"),
                    }
                }
            }
            at += u64::try_from(length).map_err(|why| why.to_string())?;
        }
        Ok(writes)
    }

    fn commit(
        &self,
        number: u64,
        ops: &[skein_kv::Op],
        limits: &codec::View,
        names: &[core::settings::ModelName],
        connector: &jig_test_connector::Limits,
    ) -> Result<Commit, String> {
        let mut writes = Vec::new();
        let mut log_ends = BTreeMap::new();
        for op in ops {
            match op {
                skein_kv::Op::Append { .. } | skein_kv::Op::Drop { .. } => {
                    unreachable!("decoded commit frames contain map operations")
                }
                skein_kv::Op::Put { key, value } => {
                    if let Some((log, end)) = logs::extent(key, value) {
                        writes.extend(self.log_writes(log, end, limits, names)?);
                        log_ends.insert(log, Some(end));
                    } else if let Some(key) = keys::decode(key) {
                        let row = self
                            .decode(&key, value, ops, limits, names)
                            .ok_or_else(|| format!("real stored row {key:?} decodes, head {:?}", value.get(..2)))?;
                        writes.push(root::Write::Save(root::Record::Core(row)));
                    } else if let Some(keys::Own::Transcript { task }) = keys::decode_own(key) {
                        let place = codec::component::Transcript::decode(value)
                            .map_err(|why| format!("real transcript place: {why:?}"))?;
                        let name = format!("transcripts/{:016x}/{task:016x}", task >> 12).into_bytes();
                        let bytes = self.files.get(&name).ok_or("transcript write precedes map commit")?;
                        let mut at = usize::try_from(self.lengths.get(&task).copied().unwrap_or(0))
                            .map_err(|why| format!("fixture transcript offset: {why:?}"))?;
                        while at
                            < usize::try_from(place.length)
                                .map_err(|why| format!("fixture transcript length: {why:?}"))?
                        {
                            let len = u32::from_be_bytes(
                                bytes[at..at + 4].try_into().map_err(|why| format!("frame length: {why:?}"))?,
                            ) as usize;
                            let turn = transcripts::frame::decode(&bytes[at..at + len], limits)
                                .map_err(|why| format!("whole real transcript frame: {why:?}"))?;
                            writes.push(root::Write::Save(root::Record::Core(core::Record::Core(
                                core::CoreRecord::Turn(turn),
                            ))));
                            at += len;
                        }
                    } else if key.first() == Some(&keys::APPLICATION) {
                        let (number, _) =
                            jig_test_store::keys::decode(&key[1..], connector).ok_or("real application key")?;
                        let record = jig_test_store::records::decode(value, connector)
                            .map_err(|why| format!("real application row: {why:?}"))?;
                        writes.push(root::Write::Save(root::Record::Connector { number, record }));
                    }
                }
                skein_kv::Op::Erase { key } => {
                    if key.starts_with(&jig_protocol_store::logs::EXTENTS) && key.len() == 10 {
                        let log = Reader::new(&key[2..]).u64().ok_or("log name")?;
                        log_ends.insert(log, None);
                        if log < OUTPUT_BASE {
                            if log % 2 == 1 {
                                writes.push(root::Write::DropTranscript { task: log / 2 });
                            } else {
                                writes.push(root::Write::DropHistory { task: log / 2 });
                            }
                        }
                    } else if keys::logged(key).is_some() {
                        // Map-copy erases are not logical erases: the history record says which keys go.
                    } else if let Some(key) = keys::decode(key) {
                        writes.push(root::Write::Erase(root::Key::Core(key)));
                    } else if let Some(keys::Own::History { task }) = keys::decode_own(key) {
                        writes.push(root::Write::DropHistory { task });
                    } else if let Some(keys::Own::Transcript { task }) = keys::decode_own(key) {
                        writes.push(root::Write::DropTranscript { task });
                    } else if key.first() == Some(&keys::APPLICATION) {
                        let (number, key) =
                            jig_test_store::keys::decode(&key[1..], connector).ok_or("real application key")?;
                        writes.push(root::Write::Erase(root::Key::Connector { number, key }));
                    }
                }
            }
        }
        Ok(Commit { number, writes, log_ends })
    }
}
type Frames = Vec<(u64, Box<[skein_kv::Op]>)>;

/// Applied frames have already been checked; skip their bodies and checksums.
fn check_frames(bytes: &[u8], after: u64) -> Result<Frames, String> {
    let mut reader = Reader::new(bytes);
    let mut frames = Vec::new();
    while reader.remaining() >= 26 {
        let start = bytes.len() - reader.remaining() as usize;
        {
            let (observed_value, wanted) = (&(reader.bytes(4)), &(Some(b"SKVC".as_slice())));
            if observed_value != wanted {
                return Err(format!(
                    "real KV frame magic; assertion `left == right` failed: left: {observed_value:?}, right: {wanted:?}"
                ));
            }
        }
        {
            let (observed_value, wanted) = (&(reader.u16()), &(Some(1)));
            if observed_value != wanted {
                return Err(format!(
                    "real KV frame version; assertion `left == right` failed: left: {observed_value:?}, right: {wanted:?}"
                ));
            }
        }
        let number = reader.u64().ok_or("frame number")?;
        let count = reader.u32().ok_or("frame writes")?;
        let body = reader.u32().ok_or("frame body length")?;
        if reader.remaining() < body + 4 {
            break;
        }
        if number <= after {
            reader.skip(body + 4).ok_or("applied frame body and checksum")?;
            continue;
        }
        let end = (bytes.len() - reader.remaining() as usize) + body as usize;
        let mut ops = Vec::new();
        for _ in 0..count {
            let kind = reader.u8().ok_or("write kind")?;
            let len = reader.u32().ok_or("key length")?;
            let key = reader.bytes(len).ok_or("key")?.into();
            ops.push(match kind {
                1 => {
                    let len = reader.u32().ok_or("value length")?;
                    skein_kv::Op::Put { key, value: reader.bytes(len).ok_or("value")?.into() }
                }
                2 => skein_kv::Op::Erase { key },
                _ => return Err(String::from("real KV write kind")),
            });
        }
        {
            let (observed_value, wanted) = (&(bytes.len() - reader.remaining() as usize), &(end));
            if observed_value != wanted {
                return Err(format!(
                    "whole frame operations; assertion `left == right` failed: left: {observed_value:?}, right: {wanted:?}"
                ));
            }
        }
        let expected = transcripts::frame::crc32c(&bytes[start..end]);
        {
            let (observed_value, wanted) = (&(reader.u32()), &(Some(expected)));
            if observed_value != wanted {
                return Err(format!(
                    "real KV frame checksum; assertion `left == right` failed: left: {observed_value:?}, right: {wanted:?}"
                ));
            }
        }
        frames.push((number, ops.into_boxed_slice()));
    }
    Ok(frames)
}

fn is_log(path: &[u8]) -> bool {
    store_file(path)
        .and_then(|name| name.strip_prefix(b"log-"))
        .is_some_and(|number| number.len() == 20 && number.iter().all(u8::is_ascii_digit))
}

/// Map paths carry any canonical, nonzero generation number.
fn store_file(path: &[u8]) -> Option<&[u8]> {
    let path = path.strip_prefix(b"generations/")?;
    let slash = path.iter().position(|byte| *byte == b'/')?;
    let (number, rest) = path.split_at(slash);
    let rest = rest.strip_prefix(b"/")?;
    if number.is_empty() || number.first() == Some(&b'0') || !number.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(number).ok()?.parse::<u64>().ok()?;
    rest.strip_prefix(b"store/")
}

fn frames(bytes: &[u8], after: u64) -> Frames {
    check_frames(bytes, after).unwrap_or_else(|why| panic!("{why}"))
}
