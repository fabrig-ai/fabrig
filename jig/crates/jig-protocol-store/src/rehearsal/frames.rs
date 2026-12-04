//! Walk committed transcript prefixes and task logs before planning (protocol/store/opening-rehearsal.md, 1; protocol/store/output.md, 6).
use crate::{Arrived, Below, Cursor, Event, OpenRefusal, Owner, Phase, Store, Undecoded, codec, keys, open, pages};
use alloc::boxed::Box;
use skein_codec::value::Value;
use skein_io::file;
use skein_lib::{List, Queue, Reader, Token, Writer};

pub(crate) const OWNER: Token = Token::new(0x5457);

#[derive(Clone, Copy, Debug)]
struct Type {
    family: &'static str,
    number: u16,
}

#[derive(Debug)]
pub(super) struct Walk {
    decoder: crate::registry::rehearsal::Decoder,
    value: Value,
    records: u64,
    body: Option<Type>,
    turn: Option<Type>,
    output: Option<Type>,
    ranges: Box<[skein_kv::Range]>,
    after: Option<Cursor>,
    task: u64,
    end: u64,
    at: u64,
    stage: Stage,
}
#[derive(Debug)]
enum Stage {
    Next,
    Opening,
    Length { file: Token, bytes: Writer },
    Frame { file: Token, bytes: Writer },
    Closing,
    Log { log: u64, waiting: bool },
}
#[derive(Debug)]
struct Unread {
    family: &'static str,
    version: u16,
}

impl Walk {
    pub(super) fn new(store: &Store, decoder: crate::registry::rehearsal::Decoder, records: u64) -> Option<Self> {
        let mut body = None;
        let mut turn = None;
        let mut output = None;
        for set in store.owner_sets.sets {
            for family in set.families {
                if set.owner == Owner::Jig
                    && let Some(record) = family.output
                {
                    output = Some(Type { family: family.name, number: record.number });
                }
                if let Some(frame) = family.frames {
                    let ty = Type { family: family.name, number: frame.number };
                    match set.owner {
                        Owner::Jig => body = Some(ty),
                        Owner::Smith => turn = Some(ty),
                        Owner::Skein | Owner::Application => unreachable!("admitted frames slots"),
                    }
                }
            }
        }
        let mut ranges = List::with_capacity(3);
        if turn.is_some() {
            ranges.push(skein_kv::Range::prefix(&[0, 1])).expect("three ranges");
            ranges.push(skein_kv::Range::prefix(&[0, 11])).expect("three ranges");
        }
        if output.is_some() {
            const OUTPUT_END: u64 = crate::logs::OUTPUT_BASE + (1 << 62_u32);
            let start = crate::logs::extent_key(crate::logs::OUTPUT_BASE);
            let end = Some(crate::logs::extent_key(OUTPUT_END));
            ranges.push(skein_kv::Range { start, end }).expect("three ranges");
        }
        if ranges.is_empty() {
            return None;
        }
        Some(Self {
            decoder,
            value: Value::with_room(store.limits.store.page.bytes),
            records,
            body,
            turn,
            output,
            ranges: ranges.into_boxed(),
            after: None,
            task: 0,
            end: 0,
            at: 0,
            stage: Stage::Next,
        })
    }

    fn start_log(&mut self, log: u64, end: u64) {
        self.end = end;
        if end != 0 {
            self.stage = Stage::Log { log, waiting: false };
        }
    }

    fn bad_frame(&self) -> Unread {
        let family = match self.body {
            Some(body) => body.family,
            None => self.turn.expect("transcript walk has a turn type").family,
        };
        Unread { family, version: 0 }
    }

    fn decode_turn(&mut self, store: &Store, bytes: Box<[u8]>) -> Result<(), Unread> {
        let ty = self.turn.expect("transcript walk has a turn type");
        let turn = match self.body {
            Some(body) => match self.decoder.transcript(body.family, body.number, ty.family, &mut self.value, bytes) {
                Ok(turn) => turn,
                Err(version) => return Err(Unread { family: body.family, version }),
            },
            None => codec::core::read_turn(&bytes, &store.codec_limits).or(Err(self.bad_frame()))?.transcript,
        };
        self.decode(ty, turn)
    }

    fn decode(&mut self, ty: Type, bytes: Box<[u8]>) -> Result<(), Unread> {
        if let Err(version) = self.decoder.decode(ty.family, ty.number, &mut self.value, bytes) {
            return Err(Unread { family: ty.family, version });
        }
        self.records = self.records.checked_add(1).expect("bounded disk counts fit in u64");
        drop(self.value.take());
        Ok(())
    }
}

pub(crate) fn ready(store: &Store) -> bool {
    let Some(state) = &store.rehearsal else { return false };
    let Some(walk) = &state.frames else { return false };
    match walk.stage {
        Stage::Next | Stage::Log { waiting: false, .. } => true,
        Stage::Opening
        | Stage::Length { .. }
        | Stage::Frame { .. }
        | Stage::Closing
        | Stage::Log { waiting: true, .. } => false,
    }
}

pub(crate) fn fire(store: &mut Store, above: &mut Queue<Event>, below: &mut Below) {
    if !ready(store) {
        return;
    }
    let mut walk = super::state(store).frames.take().expect("ready walk");
    let owner = super::state(store).owner;
    match walk.stage {
        Stage::Next => match next(store, &mut walk, below) {
            Ok(true) => {
                super::decoded(store, walk.records, above);
                open::open(store, owner, above, below);
            }
            Ok(false) => super::state(store).frames = Some(walk),
            Err(()) => open::refuse(store, owner, OpenRefusal::Failed, above),
        },
        Stage::Log { log, waiting: false } => {
            let at = walk.at;
            walk.stage = Stage::Log { log, waiting: true };
            super::state(store).frames = Some(walk);
            let mut events = Queue::uncapped();
            skein_kv::down(
                &mut store.stores.store,
                &crate::memory_env(store.limits.store),
                skein_kv::Request::ReadLog {
                    owner: OWNER,
                    log,
                    at,
                    direction: skein_kv::Direction::Forward,
                    max: store.limits.store.page.bytes,
                    rows: 1,
                },
                &mut events,
                &mut below.store,
            );
            crate::directory::events_up(store, false, &mut events, above, below);
        }
        Stage::Opening
        | Stage::Length { .. }
        | Stage::Frame { .. }
        | Stage::Closing
        | Stage::Log { waiting: true, .. } => unreachable!("only ready steps fire"),
    }
}

fn next(store: &mut Store, walk: &mut Walk, below: &mut Below) -> Result<bool, ()> {
    let page = pages::reader::walk(store, &walk.ranges, walk.after.as_ref(), 1).or(Err(()))?;
    let Some(row) = page.rows.into_iter().next() else { return Ok(true) };
    walk.after = Some(row.cursor);
    walk.at = 0;
    if row.row.key.starts_with(&crate::logs::EXTENTS) {
        let (log, end) = crate::logs::extent_row(&row.row.key, &row.row.value).ok_or(())?;
        walk.start_log(log, end);
        return Ok(false);
    }
    match keys::decode_own(&row.row.key).ok_or(())? {
        keys::Own::Transcript { task } => {
            walk.task = task;
            walk.end = codec::component::Transcript::decode(&row.row.value).or(Err(()))?.length;
            if walk.end != 0 {
                let path = path(task);
                let source = super::source(store);
                below.transcripts.push(file::Request::OpenReadNoFollow { owner: OWNER, root: source.fd, name: path });
                walk.stage = Stage::Opening;
            }
        }
        keys::Own::TurnLog { task } => {
            let log = crate::logs::turns(task).ok_or(())?;
            walk.start_log(log, store.stores.store.log_end(log));
        }
        keys::Own::Format
        | keys::Own::Floor
        | keys::Own::Wires
        | keys::Own::Attempt { .. }
        | keys::Own::Opening(_)
        | keys::Own::Layout { .. }
        | keys::Own::Text(_)
        | keys::Own::Job { .. }
        | keys::Own::History { .. }
        | keys::Own::LogAttempt { .. }
        | keys::Own::OutputPlace { .. } => return Err(()),
    }
    Ok(false)
}

fn path(task: u64) -> Box<[u8]> {
    let name = crate::transcripts::path(task);
    let directory = crate::generations::TRANSCRIPTS;
    let capacity = directory.len().checked_add(1).expect("fixed path").checked_add(name.len()).expect("fixed path");
    let mut path = Writer::new(capacity);
    path.put(directory).expect("fixed path");
    path.put(b"/").expect("fixed path");
    path.put(&name).expect("fixed path");
    path.finish()
}

pub(crate) fn file(store: &mut Store, arrived: Arrived, above: &mut Queue<Event>, below: &mut Below) {
    let Some(mut walk) = super::state(store).frames.take() else { return };
    let stage = core::mem::replace(&mut walk.stage, Stage::Next);
    match advance(store, &mut walk, stage, arrived.event, below) {
        Ok(()) => super::state(store).frames = Some(walk),
        Err(error) => unread(store, &walk, error, above),
    }
}

fn advance(store: &Store, walk: &mut Walk, stage: Stage, event: file::Event, below: &mut Below) -> Result<(), Unread> {
    match stage {
        Stage::Opening => {
            let file::Event::Opened { file, len, .. } = event else { return Err(walk.bad_frame()) };
            if len < walk.end || walk.end < 4 {
                return Err(walk.bad_frame());
            }
            start_length(walk, file, below);
        }
        Stage::Length { file, mut bytes } => {
            if !append(walk, file, event, &mut bytes, below)? {
                walk.stage = Stage::Length { file, bytes };
                return Ok(());
            }
            let prefix = bytes.finish();
            let length = Reader::new(&prefix).u32().ok_or(walk.bad_frame())?;
            if length < crate::transcripts::frame::WRAPPER_BYTES
                || length > store.limits.store.page.bytes
                || u64::from(length) > walk.end.checked_sub(walk.at).ok_or(walk.bad_frame())?
            {
                return Err(walk.bad_frame());
            }
            let mut bytes = Writer::new(skein_lib::usize_of(length));
            bytes.put(&prefix).or(Err(walk.bad_frame()))?;
            demand(
                file,
                walk.at.checked_add(4).ok_or(walk.bad_frame())?,
                length.checked_sub(4).ok_or(walk.bad_frame())?,
                below,
            );
            walk.stage = Stage::Frame { file, bytes };
        }
        Stage::Frame { file, mut bytes } => {
            if !append(walk, file, event, &mut bytes, below)? {
                walk.stage = Stage::Frame { file, bytes };
                return Ok(());
            }
            let raw = bytes.finish();
            let body = crate::transcripts::frame::body(&raw).or(Err(walk.bad_frame()))?;
            walk.decode_turn(store, Box::from(body))?;
            walk.at = walk.at.checked_add(skein_lib::len_u64(raw.len())).ok_or(walk.bad_frame())?;
            if walk.at == walk.end {
                below.transcripts.push(file::Request::Close { owner: OWNER, file });
                walk.stage = Stage::Closing;
            } else if walk.end.checked_sub(walk.at).ok_or(walk.bad_frame())? >= 4 {
                start_length(walk, file, below);
            } else {
                return Err(walk.bad_frame());
            }
        }
        Stage::Closing => {
            if !matches_closed(event) {
                return Err(walk.bad_frame());
            }
        }
        Stage::Next | Stage::Log { .. } => return Err(walk.bad_frame()),
    }
    Ok(())
}

fn start_length(walk: &mut Walk, file: Token, below: &mut Below) {
    demand(file, walk.at, 4, below);
    walk.stage = Stage::Length { file, bytes: Writer::new(4) };
}
fn demand(file: Token, offset: u64, max: u32, below: &mut Below) {
    below.transcripts.push(file::Request::ReadAt { owner: OWNER, file, offset, max });
}
fn append(walk: &Walk, file: Token, event: file::Event, bytes: &mut Writer, below: &mut Below) -> Result<bool, Unread> {
    let file::Event::Read { bytes: read, .. } = event else { return Err(walk.bad_frame()) };
    if read.is_empty() || bytes.put(&read).is_err() {
        return Err(walk.bad_frame());
    }
    if bytes.room() == 0 {
        return Ok(true);
    }
    demand(
        file,
        walk.at.checked_add(skein_lib::len_u64(bytes.written())).ok_or(walk.bad_frame())?,
        u32::try_from(bytes.room()).or(Err(walk.bad_frame()))?,
        below,
    );
    Ok(false)
}
#[expect(clippy::match_like_matches_macro, reason = "step code uses if let for a single match")]
fn matches_closed(event: file::Event) -> bool {
    if let file::Event::Closed { .. } = event { true } else { false }
}

pub(crate) fn log(store: &mut Store, records: Option<Box<[skein_kv::LogRecord]>>, above: &mut Queue<Event>) {
    let Some(mut walk) = super::state(store).frames.take() else { return };
    match log_record(store, &mut walk, records) {
        Ok(()) => super::state(store).frames = Some(walk),
        Err(error) => unread(store, &walk, error, above),
    }
}
fn log_record(store: &Store, walk: &mut Walk, records: Option<Box<[skein_kv::LogRecord]>>) -> Result<(), Unread> {
    let Stage::Log { log, waiting: true } = walk.stage else { return Err(walk.bad_frame()) };
    let output = if log >= crate::logs::OUTPUT_BASE { walk.output } else { None };
    let bad = match output {
        Some(ty) => Unread { family: ty.family, version: 0 },
        None => walk.bad_frame(),
    };
    let Some(records) = records else { return Err(bad) };
    let mut records = records.into_iter();
    let Some(record) = records.next() else { return Err(bad) };
    if records.next().is_some() || record.at != walk.at || record.end <= record.at || record.end > walk.end {
        return Err(bad);
    }
    let bytes = record.record.ok_or(bad)?;
    match output {
        Some(ty) => walk.decode(ty, bytes)?,
        None => walk.decode_turn(store, bytes)?,
    }
    walk.at = record.end;
    walk.stage = if walk.at == walk.end { Stage::Next } else { Stage::Log { log, waiting: false } };
    Ok(())
}

#[expect(clippy::disallowed_methods, reason = "the file and log path builders return fixed ASCII names")]
fn unread(store: &mut Store, walk: &Walk, error: Unread, above: &mut Queue<Event>) {
    let name = if let Stage::Log { log, .. } = walk.stage { skein_kv::log_path(log) } else { path(walk.task) };
    let transcript = Box::from(core::str::from_utf8(&name).expect("ascii name"));
    store.phase = Phase::Stopped;
    above.push(Event::Undecodable {
        owner: super::state(store).owner,
        family: Box::from(error.family),
        version: u32::from(error.version),
        at: Undecoded::Frame { transcript, offset: walk.at },
    });
}
