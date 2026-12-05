//! A copy keeps file records, not their pieces (temper/docs/design/domain/copies/files.md, 4 and 5.1).
use super::{Domain, Env, Limits, Request, copy_branch, emit};
use crate::{ChatFilePiece, HandedFileLine, HandedFileRecord, Key, News, Stored, Topic, Unhand, Unhanded};
use alloc::boxed::Box;
use sha2::{Digest, Sha256};
use skein_lib::{Decimal, List, Map, Queue, bytes, usize_of};

pub const PIECE_BYTES: u32 = 65_536;
const NAME_WORDS: &[u8] =
    b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'";
const ORDER_WORDS: &[u8] = b"a piece out of order";
pub const ATTEMPT_WORDS: &[u8] = b"only the chat's live attempt may hand files";

#[derive(Debug, Hash)]
pub(super) struct Files {
    kept: Map<u64, HandedFileRecord>,
    bytes: u64,
    incoming: Option<Incoming>,
}

#[derive(Debug, Hash)]
struct Incoming {
    record: HandedFileRecord,
    pieces: List<ChatFilePiece>,
}

/// One ask from an assigned worker.
#[derive(Debug)]
pub struct HandPiece {
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub offset: u32,
    pub bytes: Box<[u8]>,
}

impl Domain {
    /// A kept record may be read repeatedly, but its pieces live in the store alone.
    #[must_use]
    pub fn handed_file(&self, task: u64, number: u64) -> Option<&HandedFileRecord> {
        self.handed_files.get(&task)?.kept.get(&number)
    }

    /// Admit a piece from a fenced workspace. None means a whole file is still incoming.
    /// Only the keeping decision publishes a number and writes its bytes.
    pub fn hand_piece(
        &mut self,
        env: &Env<Limits>,
        task: u64,
        attempt: u64,
        piece: HandPiece,
        out: &mut Queue<Request>,
    ) -> Result<Option<u64>, Box<[u8]>> {
        let Some(copy) = self.copies.get_mut(&task) else { return Err(ATTEMPT_WORDS.into()) };
        if self.releases.contains_key(&task) {
            return Err(closed_words(task));
        }
        let Some(turn) = copy.turn else { return Err(ATTEMPT_WORDS.into()) };
        if turn.attempt != attempt {
            return Err(ATTEMPT_WORDS.into());
        }
        let Some(number) = copy.handed_files.checked_add(1) else {
            return Err(b"the chat has no more handed file numbers".as_slice().into());
        };
        let files = files_for(&mut self.handed_files, task);
        if piece.offset == 0 {
            files.incoming = None;
            check_start(files, &env.limits, attempt, &piece)?;
            files.incoming = Some(Incoming {
                record: HandedFileRecord {
                    task,
                    number,
                    name: piece.name.clone(),
                    size: piece.size,
                    sha256: piece.sha256,
                    attempt,
                    at: env.wall.as_nanos(),
                    received: 0,
                },
                pieces: List::with_capacity(piece.size.div_ceil(PIECE_BYTES)),
            });
        }
        let Some(incoming) = files.incoming.as_mut() else { return Err(ORDER_WORDS.into()) };
        let record = &mut incoming.record;
        if record.attempt != attempt
            || record.name != piece.name
            || record.size != piece.size
            || record.sha256 != piece.sha256
            || record.received != piece.offset
            || piece.bytes.len() != usize_of(record.size.saturating_sub(record.received).min(PIECE_BYTES))
        {
            if piece.offset == 0 {
                files.incoming = None;
            }
            return Err(ORDER_WORDS.into());
        }
        record.received = record.received.saturating_add(u32::try_from(piece.bytes.len()).expect("one piece"));
        if !piece.bytes.is_empty() {
            incoming.pieces.push(ChatFilePiece { bytes: piece.bytes }).expect("room for each of the file's pieces");
        }
        if record.received < record.size {
            return Ok(None);
        }
        let mut incoming = files.incoming.take().expect("the completed incoming file");
        let mut hash = Sha256::new();
        for piece in &incoming.pieces {
            hash.update(&piece.bytes);
        }
        if <[u8; 32]>::from(hash.finalize()) != incoming.record.sha256 {
            return Err(b"its bytes don't match its SHA-256".as_slice().into());
        }
        incoming.record.at = env.wall.as_nanos();
        for (index, piece) in incoming.pieces.into_boxed().into_iter().enumerate() {
            save(Stored::HandedPiece { task, number, index: u32::try_from(index).expect("bounded file"), piece }, out);
        }
        save(Stored::HandedFile(incoming.record.clone()), out);
        keep(files, incoming.record);
        trim(files, &env.limits, out);
        copy.handed_files = number;
        copy_branch::save(copy, out);
        Ok(Some(number))
    }
}

#[must_use]
pub fn closed_words(task: u64) -> Box<[u8]> {
    bytes::concat(&[b"chat ", Decimal::of(task).as_bytes(), b" is closed"])
}

fn files_for(files: &mut Map<u64, Files>, task: u64) -> &mut Files {
    if !files.contains_key(&task) {
        files.insert(task, Files { kept: Map::uncapped(), bytes: 0, incoming: None }).expect("one entry per copy");
    }
    files.get_mut(&task).expect("the chat's files")
}

#[expect(clippy::disallowed_methods, reason = "the byte-shaped file name needs a Unicode control-character check")]
fn check_start(files: &Files, limits: &Limits, attempt: u64, piece: &HandPiece) -> Result<(), Box<[u8]>> {
    let Ok(name) = core::str::from_utf8(&piece.name) else { return Err(NAME_WORDS.into()) };
    if name.is_empty() || name.len() > 128 || name.starts_with('.') || name.contains('/') {
        return Err(NAME_WORDS.into());
    }
    for c in name.chars() {
        if c.is_control() {
            return Err(NAME_WORDS.into());
        }
    }
    if piece.size > limits.chat_file_bytes {
        return Err(too_large(limits));
    }
    let mut count = 1_u32;
    let mut total = u64::from(piece.size);
    for (_, file) in &files.kept {
        if file.attempt == attempt {
            count = count.saturating_add(1);
            total = total.saturating_add(u64::from(file.size));
        }
    }
    if count > limits.chat_hand_files || total > u64::from(limits.chat_hand_bytes) {
        return Err(past_turn(limits));
    }
    Ok(())
}

fn too_large(limits: &Limits) -> Box<[u8]> {
    bytes::concat(&[b"larger than ", Decimal::of(u64::from(limits.chat_file_bytes)).as_bytes(), b" bytes"])
}

fn past_turn(limits: &Limits) -> Box<[u8]> {
    bytes::concat(&[
        b"past this turn's ",
        Decimal::of(u64::from(limits.chat_hand_files)).as_bytes(),
        b" files and ",
        Decimal::of(u64::from(limits.chat_hand_bytes)).as_bytes(),
        b" bytes",
    ])
}

fn save(record: Stored, out: &mut Queue<Request>) {
    emit(out, Request::Save { record, release: None, read_afresh: None });
}

fn erase(row: &HandedFileRecord, out: &mut Queue<Request>) {
    let HandedFileRecord { task, number, received, .. } = *row;
    emit(out, Request::Erase { key: Key::HandedFile { task, number } });
    for index in 0..received.div_ceil(PIECE_BYTES) {
        emit(out, Request::Erase { key: Key::HandedPiece { task, number, index } });
    }
}

fn keep(files: &mut Files, row: HandedFileRecord) {
    files.bytes = files.bytes.saturating_add(u64::from(row.size));
    assert!(files.kept.insert(row.number, row).expect("bounded chat files").is_none(), "a number is only kept once");
}

fn trim(files: &mut Files, limits: &Limits, out: &mut Queue<Request>) {
    while files.kept.len() > limits.chat_kept_files || files.bytes > u64::from(limits.chat_kept_bytes) {
        let (&number, _) = files.kept.iter().next().expect("overfull kept files");
        let row = files.kept.remove(&number).expect("oldest kept file");
        files.bytes = files.bytes.saturating_sub(u64::from(row.size));
        erase(&row, out);
    }
}

pub(super) fn restore(d: &mut Domain, limits: &Limits, row: HandedFileRecord, out: &mut Queue<Request>) {
    let issued = match d.copies.get(&row.task) {
        Some(copy) => row.number > 0 && row.number <= copy.handed_files,
        None => false,
    };
    if row.received != row.size || !issued {
        erase(&row, out);
        return;
    }
    let files = files_for(&mut d.handed_files, row.task);
    keep(files, row);
    trim(files, limits, out);
}

pub(super) fn lines(d: &Domain, task: u64) -> Box<[HandedFileLine]> {
    let Some(files) = d.handed_files.get(&task) else { return Box::new([]) };
    let mut lines = List::with_capacity(files.kept.len());
    for (_, row) in files.kept.iter().rev() {
        lines
            .push(HandedFileLine {
                number: row.number,
                name: row.name.clone(),
                size: row.size,
                sha256: row.sha256,
                run: row.attempt,
                at: skein_lib::Wall::from_nanos(row.at),
            })
            .expect("one line per kept file");
    }
    lines.into_boxed()
}

pub(super) fn finished(d: &mut Domain, task: u64, attempt: u64) {
    if let Some(files) = d.handed_files.get_mut(&task)
        && let Some(incoming) = &files.incoming
        && incoming.record.attempt == attempt
    {
        files.incoming = None;
    }
}

pub(super) fn closed(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    if let Some(files) = d.handed_files.remove(&task) {
        for (_, row) in &files.kept {
            erase(row, out);
        }
    }
}

pub(super) fn news(
    d: &Domain,
    limits: &Limits,
    task: u64,
    unhanded: Box<[Unhanded]>,
    more: u32,
    out: &mut Queue<Request>,
) {
    if d.releases.contains_key(&task) {
        return;
    }
    for file in unhanded {
        let why: Box<[u8]> = match file.why {
            Unhand::NotRegular => b"not a regular file".as_slice().into(),
            Unhand::Name => NAME_WORDS.into(),
            Unhand::TooLarge => too_large(limits),
            Unhand::PastTurn => past_turn(limits),
            Unhand::Unreadable => b"it couldn't be read".as_slice().into(),
            Unhand::Refused { words } => words,
            Unhand::Unanswered => b"the engine didn't answer".as_slice().into(),
        };
        tell(d, task, bytes::concat(&[b"Not handed: ", &file.name, b": ", &why, b"."]), out);
    }
    if more != 0 {
        tell(
            d,
            task,
            bytes::concat(&[b"And ", Decimal::of(u64::from(more)).as_bytes(), b" more files weren't handed."]),
            out,
        );
    }
}

fn tell(d: &Domain, task: u64, words: Box<[u8]>, out: &mut Queue<Request>) {
    super::publish(d, Topic::Copy { holder: task }, News::UnhandedFile { words }, out);
}
