//! Waiting uploads and their sent history (temper/docs/design/domain/copies/files.md, 3 and 5.4).
use super::{Domain, Env, Key, Limits, Request, Stored, copy_branch, copy_holdings};
use crate::workspace::WaitingFile;
use crate::{
    ApplicationOutcome, ChatFilePiece, CopyHoldingKind, CopyRecord, FileAnswer, FileChat, FilePiece, FileUpload,
    SentFile, SentFileLine, SentFileState, WaitingFileRecord,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Duration, List, Map, Queue, Token, Wall, bytes, sha256};

const PIECE: u32 = 65_536;
const SENT_HISTORY: u32 = 64;
const SENT_LINES: u32 = 80;
const FILE_NAME: &[u8] =
    b"a file's name is 1 to 128 bytes of UTF-8, with no '/' or control character, not starting with '.'";

#[expect(clippy::too_many_arguments, reason = "the keyed request and its task facts accompany the upload")]
pub(super) fn application(
    d: &mut Domain,
    env: &Env<Limits>,
    request: Token,
    token: Token,
    retention: Duration,
    person: Option<u64>,
    upload: FileUpload,
    chat: Option<&FileChat>,
    out: &mut Queue<Request>,
) {
    if !crate::adoption::room(d, env, request, out) {
        return;
    }
    let answer = intake(d, env, person, upload, chat, out);
    let pending = crate::adoption::Pending { token, retention, observed: None, opening: None };
    crate::adoption::finish(d, env, request, pending, ApplicationOutcome::File(answer), out);
}

impl Domain {
    /// A keyed upload to an unreadable task retains the ordinary core refusal.
    pub fn file_task_unread(
        &mut self,
        env: &Env<Limits>,
        request: Token,
        token: Token,
        retention: Duration,
        out: &mut Queue<Request>,
    ) {
        if crate::adoption::room(self, env, request, out) {
            let pending = crate::adoption::Pending { token, retention, observed: None, opening: None };
            let outcome = ApplicationOutcome::CoreRefused(jig_domain_core_vocabulary::people::Refusal::Unknown);
            crate::adoption::finish(self, env, request, pending, outcome, out);
        }
    }
}

fn intake(
    d: &mut Domain,
    env: &Env<Limits>,
    person: Option<u64>,
    upload: FileUpload,
    chat: Option<&FileChat>,
    out: &mut Queue<Request>,
) -> FileAnswer {
    let task = upload.task();
    let t = Decimal::of(task);
    let Some(chat) = chat else {
        return refused(&[b"task ", t.as_bytes(), b" holds no copy, so it takes no file"]);
    };
    if d.copy(task).is_none() {
        return refused(&[b"task ", t.as_bytes(), b" holds no copy, so it takes no file"]);
    }
    if Some(chat.requester) != person {
        return refused(&[
            b"only person ",
            Decimal::of(chat.requester).as_bytes(),
            b" sends chat ",
            t.as_bytes(),
            b" files",
        ]);
    }
    if chat.closed || d.releases.contains_key(&task) {
        return refused(&[b"chat ", t.as_bytes(), b" is closed"]);
    }
    let number = match &upload {
        FileUpload::Start(_) => None,
        FileUpload::Piece(piece) => Some(piece.number),
    };
    if expire(d, env, task, number, out) {
        return refused(&[
            b"sent file ",
            Decimal::of(number.expect("the expired piece's number")).as_bytes(),
            b" was dropped an hour after its start",
        ]);
    }
    match upload {
        FileUpload::Start(call) => start(d, env, chat, call, out),
        FileUpload::Piece(call) => piece(d, env.wall, chat, call, out),
    }
}

fn refused(words: &[&[u8]]) -> FileAnswer {
    FileAnswer::Refused(bytes::concat(words))
}

#[expect(
    clippy::disallowed_methods,
    reason = "the wire carries raw bytes; the chat file name rule refuses non-UTF-8 here"
)]
fn valid_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 128 || name.starts_with(b".") || name.contains(&b'/') {
        return false;
    }
    let Ok(text) = core::str::from_utf8(name) else { return false };
    for c in text.chars() {
        if c.is_control() {
            return false;
        }
    }
    true
}

fn start(
    d: &mut Domain,
    env: &Env<Limits>,
    chat: &FileChat,
    call: crate::SendFile,
    out: &mut Queue<Request>,
) -> FileAnswer {
    let crate::SendFile { task, name, size, sha256 } = call;
    if !valid_name(&name) {
        return refused(&[FILE_NAME]);
    }
    let limits = &env.limits;
    if size > limits.chat_file_bytes {
        return refused(&[
            &name,
            b" is ",
            Decimal::of(u64::from(size)).as_bytes(),
            b" bytes, past a file's ",
            Decimal::of(u64::from(limits.chat_file_bytes)).as_bytes(),
        ]);
    }
    let mut files = 1_u32;
    let mut total = u64::from(size);
    let mut incoming = None;
    for (&(_, number), row) in d.waiting_files.range((task, 0)..=(task, u64::MAX)) {
        if row.name == name {
            if row.admitted.is_none() {
                incoming = Some(number);
            }
        } else {
            files = files.saturating_add(1);
            total = total.saturating_add(u64::from(row.size));
        }
    }
    if files > limits.chat_waiting_files || total > u64::from(limits.chat_waiting_bytes) {
        return refused(&[
            b"chat ",
            Decimal::of(task).as_bytes(),
            b"'s waiting files would pass ",
            Decimal::of(u64::from(limits.chat_waiting_files)).as_bytes(),
            b" files and ",
            Decimal::of(u64::from(limits.chat_waiting_bytes)).as_bytes(),
            b" bytes",
        ]);
    }
    let copy = d.copies.get_mut(&task).expect("admitted upload names a copy");
    let Some(number) = copy.sent_files.checked_add(1) else {
        return refused(&[b"chat has no more sent file numbers"]);
    };
    if size == 0 && sha256 != sha256::digest(b"") {
        return mismatch(number);
    }
    copy.sent_files = number;
    copy_branch::save(copy, out);
    if let Some(incoming) = incoming {
        erase(d, task, incoming, out);
    }
    let row = WaitingFileRecord {
        task,
        number,
        name,
        size,
        sha256,
        started: env.wall.as_nanos(),
        received: 0,
        admitted: None,
        holding: None,
    };
    if size == 0 { admit(d, env.wall, chat, row, out) } else { keep(d, row, out) }
}

fn piece(d: &mut Domain, now: Wall, chat: &FileChat, call: FilePiece, out: &mut Queue<Request>) -> FileAnswer {
    let FilePiece { task, number, offset, bytes } = call;
    let Some(mut row) = d.waiting_files.get(&(task, number)).cloned() else { return no_pieces(number) };
    if row.admitted.is_some() {
        return no_pieces(number);
    }
    if offset != row.received {
        return refused(&[
            b"sent file ",
            Decimal::of(number).as_bytes(),
            b" holds ",
            Decimal::of(u64::from(row.received)).as_bytes(),
            b" bytes, so its next piece starts there",
        ]);
    }
    let length = row.size.saturating_sub(offset).min(PIECE);
    if bytes.len() != skein_lib::usize_of(length) || length == 0 {
        return refused(&[b"a piece holds 65,536 bytes, or the file's last bytes"]);
    }
    row.received = offset.saturating_add(length);
    let whole = row.received == row.size;
    if whole && digest(d, task, number, &bytes) != row.sha256 {
        erase(d, task, number, out);
        copy_branch::marked(task, out);
        return mismatch(number);
    }
    let index = offset.checked_div(PIECE).expect("positive piece size");
    let piece = ChatFilePiece { bytes };
    out.push(Request::Save {
        record: Stored::WaitingPiece { task, number, index, piece: piece.clone() },
        read_afresh: None,
        release: None,
    });
    d.waiting_pieces.insert((task, number, index), piece).expect("one row per admitted piece");
    if whole { admit(d, now, chat, row, out) } else { keep(d, row, out) }
}

fn no_pieces(number: u64) -> FileAnswer {
    refused(&[b"sent file ", Decimal::of(number).as_bytes(), b" takes no more pieces"])
}

fn mismatch(number: u64) -> FileAnswer {
    refused(&[b"sent file ", Decimal::of(number).as_bytes(), b"'s bytes don't match its SHA-256"])
}

fn digest(d: &Domain, task: u64, number: u64, tail: &[u8]) -> [u8; 32] {
    let mut hash = sha256::Sha256::new();
    for (_, piece) in d.waiting_pieces.range((task, number, 0)..=(task, number, u32::MAX)) {
        hash.update(&piece.bytes);
    }
    hash.update(tail);
    hash.finish()
}

fn admit(
    d: &mut Domain,
    now: Wall,
    chat: &FileChat,
    mut row: WaitingFileRecord,
    out: &mut Queue<Request>,
) -> FileAnswer {
    let (task, number) = (row.task, row.number);
    let mut previous = None;
    for (&(_, other), file) in d.waiting_files.range((task, 0)..=(task, u64::MAX)) {
        if file.admitted.is_some() && file.name == row.name {
            previous = Some(other);
            break;
        }
    }
    if let Some(previous) = previous {
        erase(d, task, previous, out);
    }
    let (where_it_is, end): (&[u8], &[u8]) =
        if chat.during_turn { (b" bytes: it reaches ", b" at your next turn.") } else { (b" bytes: it is ", b".") };
    let words = bytes::concat(&[
        b"Your person sent ",
        &row.name,
        b", ",
        Decimal::of(u64::from(row.size)).as_bytes(),
        where_it_is,
        &chat.received,
        b"/",
        &row.name,
        end,
    ]);
    row.admitted = Some(now.as_nanos());
    let answer = keep(d, row, out);
    copy_holdings::start(d, task, CopyHoldingKind::SentFile(number), now, &words, out);
    answer
}

fn keep(d: &mut Domain, row: WaitingFileRecord, out: &mut Queue<Request>) -> FileAnswer {
    let (task, number) = (row.task, row.number);
    let answer = FileAnswer::Sent { task, number, received: row.received, admitted: row.admitted.is_some() };
    out.push(Request::Save { record: Stored::WaitingFile(row.clone()), read_afresh: None, release: None });
    d.waiting_files.insert((task, number), row).expect("waiting uploads are bounded at starts");
    copy_branch::marked(task, out);
    answer
}

fn erase(d: &mut Domain, task: u64, number: u64, out: &mut Queue<Request>) -> Option<WaitingFileRecord> {
    let mut row = d.waiting_files.remove(&(task, number))?;
    if let Some(holding) = &mut row.holding {
        let kind = CopyHoldingKind::SentFile(number);
        let previous = crate::findings::backstop::copy_key(task, kind, Some(holding));
        crate::findings::backstop::replace(d, previous, None);
        copy_holdings::retire(task, kind, holding, out);
    }
    let count = row.received.div_ceil(PIECE);
    for index in 0..count {
        drop(d.waiting_pieces.remove(&(task, number, index)));
        out.push(Request::Erase { key: Key::WaitingPiece { task, number, index } });
    }
    out.push(Request::Erase { key: Key::WaitingFile { task, number } });
    Some(row)
}

fn expired(row: &WaitingFileRecord, env: &Env<Limits>) -> bool {
    let span = Duration::from_secs(u64::from(env.limits.chat_incoming_seconds));
    row.admitted.is_none() && env.wall.as_nanos() >= row.started.saturating_add(span.as_nanos())
}

pub(super) fn expire(
    d: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    piece: Option<u64>,
    out: &mut Queue<Request>,
) -> bool {
    let mut numbers = List::uncapped();
    for (&(_, number), row) in d.waiting_files.range((task, 0)..=(task, u64::MAX)) {
        if expired(row, env) {
            numbers.push(number).expect("bounded incoming files");
        }
    }
    let mut dropped = false;
    for &number in &numbers {
        erase(d, task, number, out);
        dropped |= piece == Some(number);
    }
    if !numbers.is_empty() {
        copy_branch::marked(task, out);
    }
    dropped
}

pub(super) fn close(d: &mut Domain, task: u64, out: &mut Queue<Request>) {
    let mut numbers = List::uncapped();
    for (&(_, number), _) in d.waiting_files.range((task, 0)..=(task, u64::MAX)) {
        numbers.push(number).expect("bounded waiting files");
    }
    for &number in &numbers {
        erase(d, task, number, out);
    }
}

pub(super) fn restore_file(d: &mut Domain, row: WaitingFileRecord) {
    let (task, number) = (row.task, row.number);
    let kind = CopyHoldingKind::SentFile(number);
    let next = crate::findings::backstop::copy_key(task, kind, row.holding.as_ref());
    let previous = d.waiting_files.insert((task, number), row).expect("restored waiting file");
    let previous = match previous.as_ref() {
        Some(row) => crate::findings::backstop::copy_key(task, kind, row.holding.as_ref()),
        None => None,
    };
    crate::findings::backstop::replace(d, previous, next);
}

pub(super) fn restored(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut files = List::uncapped();
    for (&key, row) in &d.waiting_files {
        if expired(row, env) {
            files.push(key).expect("bounded incoming files");
        }
    }
    for &(task, number) in &files {
        erase(d, task, number, out);
        copy_branch::marked(task, out);
    }
}

pub(super) fn view(d: &Domain, copy: &CopyRecord) -> Box<[SentFileLine]> {
    let mut lines = List::with_capacity(SENT_LINES);
    for (_, row) in d.waiting_files.range((copy.task, 0)..=(copy.task, u64::MAX)).rev() {
        let (at, state) = if let Some(at) = row.admitted {
            (at, SentFileState::Waiting)
        } else {
            (row.started, SentFileState::Incoming { received: row.received })
        };
        lines
            .push(SentFileLine {
                number: row.number,
                name: row.name.clone(),
                size: row.size,
                sha256: row.sha256,
                at: Wall::from_nanos(at),
                state,
            })
            .expect("bounded waiting file lines");
    }
    // While a replacement arrives, it and the older whole file can both appear.
    for row in copy.sent.iter().rev() {
        if lines.room() == 0 {
            break;
        }
        lines
            .push(SentFileLine {
                number: row.number,
                name: row.name.clone(),
                size: row.size,
                sha256: row.sha256,
                at: Wall::from_nanos(row.at),
                state: SentFileState::Sent { run: row.attempt },
            })
            .expect("bounded sent history lines");
    }
    lines.into_boxed()
}

/// The connector's answer to a piece fetch after the root fences the attempt.
#[derive(Debug)]
pub enum WaitingPiece {
    Piece(Box<[u8]>),
    NotWaiting,
    Unadmitted,
}

impl Domain {
    #[must_use]
    pub fn waiting_file_items(&self, task: u64) -> Box<[WaitingFile]> {
        let mut files = List::with_capacity(16);
        for (_, row) in self.waiting_files.range((task, 0)..=(task, u64::MAX)) {
            if row.admitted.is_some() {
                files
                    .push(WaitingFile {
                        number: row.number,
                        name: row.name.clone(),
                        size: row.size,
                        sha256: row.sha256,
                    })
                    .expect("waiting assignment fits the wire bound");
            }
        }
        files.into_boxed()
    }

    #[must_use]
    pub fn waiting_piece(&self, task: u64, number: u64, offset: u32, assigned: bool) -> WaitingPiece {
        let Some(row) = self.waiting_files.get(&(task, number)) else { return WaitingPiece::NotWaiting };
        if !assigned || offset >= row.size || row.admitted.is_none() {
            return WaitingPiece::Unadmitted;
        }
        let index = offset.checked_div(PIECE).expect("positive piece size");
        let from = offset.checked_rem(PIECE).expect("positive piece size");
        let Some(piece) = self.waiting_pieces.get(&(task, number, index)) else { return WaitingPiece::Unadmitted };
        let Some(bytes) = piece.bytes.get(skein_lib::usize_of(from)..) else { return WaitingPiece::Unadmitted };
        WaitingPiece::Piece(bytes.into())
    }

    /// The tell's file removals, settlements and copy record share this one decision.
    pub fn received_files(&mut self, task: u64, attempt: u64, numbers: &[u64], out: &mut Queue<Request>) {
        let mut sent = Map::with_capacity(SENT_HISTORY.saturating_add(16));
        for &number in numbers {
            let Some(copy) = self.copy(task) else { return };
            let Some(assigned) = copy.file_assignment(attempt) else { return };
            if !assigned.contains(&number) {
                continue;
            }
            let Some(row) = self.waiting_files.get(&(task, number)) else { continue };
            let Some(at) = row.admitted else { continue };
            let row = erase(self, task, number, out).expect("the named waiting file");
            sent.insert(number, SentFile { number, name: row.name, size: row.size, sha256: row.sha256, at, attempt })
                .expect("one record per named waiting file");
        }
        if sent.is_empty() {
            return;
        }
        let copy = self.copies.get_mut(&task).expect("the attempt owns a copy");
        for row in &copy.sent {
            sent.insert(row.number, row.clone()).expect("sent history and the bounded tell fit");
        }
        let mut newest = List::with_capacity(SENT_HISTORY);
        for (_, row) in sent.iter().rev() {
            if newest.room() == 0 {
                break;
            }
            newest.push(row.clone()).expect("bounded sent history");
        }
        copy.sent = newest.into_boxed();
        copy.sent.reverse();
        copy_branch::save(copy, out);
        copy_branch::marked(task, out);
    }
}
