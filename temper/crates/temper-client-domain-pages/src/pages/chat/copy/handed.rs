//! A handed file read whole (temper/docs/design/client/pages/chat/files.md, 4).
use super::{Request, handle, unwatch};
use crate::{
    limits::CHAT_FILE_BYTES,
    pages::activity::{READ_FIRST, read_end, retry_after},
};
use alloc::boxed::Box;
use jig_client::{Client, Family, Handle, Readable, Readout, contract as c};
use skein_lib::{Duration, Queue, Reader, Time, Writer, sha256, usize_of};
use temper_client_protocol_wire::{
    self as wire,
    v1::{self as w, Record},
};

/// A handed file's read: under way, or how it ended.
#[derive(Debug, PartialEq, Eq)]
pub enum HandedRead {
    /// Under way: `read` bytes so far.
    Reading {
        number: u64,
        read: u32,
    },
    Read {
        number: u64,
        name: Box<[u8]>,
        bytes: Box<[u8]>,
    },
    Dropped {
        number: u64,
    },
    Unknown {
        number: u64,
    },
    /// Bytes against the SHA-256, or answers disagreeing on the file.
    Mismatch {
        number: u64,
    },
    TooLarge {
        number: u64,
        size: u32,
    },
    /// The read's end, kept whole. For an absent family record, the task read supplies the reason.
    Refused {
        number: u64,
        end: Readout,
    },
}

#[derive(Debug)]
pub(super) struct Download {
    shown: Option<HandedRead>,
    pending: Option<Pending>,
}

#[derive(Debug)]
struct Pending {
    task: u64,
    number: u64,
    handle: Handle,
    wait: Duration,
    retry_at: Option<Time>,
    source: Source,
}

#[derive(Debug)]
enum Source {
    File(Option<File>),
    Task,
}

#[derive(Debug)]
struct File {
    name: Box<[u8]>,
    size: u32,
    sha256: [u8; 32],
    bytes: Writer,
}

impl Download {
    pub(super) const fn new() -> Self {
        Self { shown: None, pending: None }
    }

    pub(super) const fn shown(&self) -> Option<&HandedRead> {
        self.shown.as_ref()
    }

    pub(super) fn reading(&self) -> bool {
        match &self.pending {
            Some(pending) => pending.reading(),
            None => false,
        }
    }

    pub(super) fn start(&mut self, task: u64, number: u64, next: &mut u64, out: &mut Queue<Request>) {
        if self.pending.is_some() {
            return;
        }
        let pending = Pending::ask(task, number, Source::File(None), next, out);
        self.pending = Some(pending);
        self.shown = Some(HandedRead::Reading { number, read: 0 });
    }

    pub(super) fn page(
        &mut self,
        now: Time,
        client: &Client,
        handle: Handle,
        page: &Readout,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        let Some(pending) = &mut self.pending else { return false };
        if pending.handle != handle || !pending.reading() {
            return false;
        }
        if read_end(client, page).transient() {
            pending.retry_at = Some(retry_after(now, &mut pending.wait));
            return true;
        }
        let Pending { task, number, source, .. } = self.pending.take().expect("the current handed read answered");
        self.shown = Some(match source {
            Source::File(file) => match page {
                Readout::Family { family: wire::FORGE, record: Some(bytes) } => match answer(bytes) {
                    Some(w::HandedFileResult::Piece(piece)) => self.piece(task, number, file, piece, next, out),
                    Some(w::HandedFileResult::Dropped) => HandedRead::Dropped { number },
                    Some(w::HandedFileResult::Unknown) => HandedRead::Unknown { number },
                    None => HandedRead::Mismatch { number },
                },
                Readout::Family { family: wire::FORGE, record: None } => {
                    // Jig hides nontransient ends of family reads. Ask as task show does.
                    self.pending = Some(Pending::ask(task, number, Source::Task, next, out));
                    return true;
                }
                Readout::Jig(_) | Readout::Limit | Readout::NotServed { .. } | Readout::Family { .. } => {
                    HandedRead::Refused { number, end: page.clone() }
                }
            },
            Source::Task => {
                let end = match page {
                    // Visibility now gives no reason for the absent file reply. Keep the absence.
                    Readout::Jig(c::ReadResult::Value(_)) => Readout::Family { family: wire::FORGE, record: None },
                    Readout::Jig(c::ReadResult::None(_))
                    | Readout::Limit
                    | Readout::NotServed { .. }
                    | Readout::Family { .. } => page.clone(),
                };
                HandedRead::Refused { number, end }
            }
        });
        true
    }

    fn piece(
        &mut self,
        task: u64,
        number: u64,
        file: Option<File>,
        piece: w::HandedFilePiece,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> HandedRead {
        let from = offset(file.as_ref());
        if piece.from != from {
            return HandedRead::Mismatch { number };
        }
        if let Some(first) = &file
            && (first.name != piece.name || first.size != piece.size || first.sha256 != piece.sha256)
        {
            return HandedRead::Mismatch { number };
        }
        if piece.size > CHAT_FILE_BYTES {
            return HandedRead::TooLarge { number, size: piece.size };
        }
        let Some(left) = piece.size.checked_sub(from) else { return HandedRead::Mismatch { number } };
        if piece.bytes.len() != usize_of(left.min(w::CEILINGS.handed_file_piece_bytes)) {
            return HandedRead::Mismatch { number };
        }
        let mut file = match file {
            Some(file) => file,
            None => File {
                name: piece.name,
                size: piece.size,
                sha256: piece.sha256,
                bytes: Writer::new(usize_of(piece.size)),
            },
        };
        file.bytes.put(&piece.bytes).expect("the checked piece fits in the handed file");
        let read = offset(Some(&file));
        if read == file.size {
            let bytes = file.bytes.finish();
            if sha256::digest(&bytes) == file.sha256 {
                HandedRead::Read { number, name: file.name, bytes }
            } else {
                HandedRead::Mismatch { number }
            }
        } else {
            self.pending = Some(Pending::ask(task, number, Source::File(Some(file)), next, out));
            HandedRead::Reading { number, read }
        }
    }

    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let Some(pending) = &mut self.pending
            && let Some(at) = pending.retry_at
            && at <= now
        {
            pending.retry_at = None;
            pending.read(out);
        }
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        self.pending.as_ref()?.retry_at
    }

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        if let Some(pending) = &self.pending
            && pending.reading()
        {
            unwatch(pending.handle, out);
        }
    }
}

impl Pending {
    fn ask(task: u64, number: u64, source: Source, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let handle = handle(*next);
        *next = next.checked_add(1).expect("chat handles fit");
        let pending = Self { task, number, handle, wait: READ_FIRST, retry_at: None, source };
        pending.read(out);
        pending
    }

    const fn reading(&self) -> bool {
        self.retry_at.is_none()
    }

    fn read(&self, out: &mut Queue<Request>) {
        let task = self.task;
        let read = match &self.source {
            Source::File(file) => {
                let piece = w::HandedFileRead { task, number: self.number, from: offset(file.as_ref()) };
                let bytes = wire::reading(&w::Reading { read: w::Read::HandedFile(piece) });
                Readable::Family {
                    scope: c::Scope::Deployment,
                    window: c::Window { rows: 1, after: None },
                    record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes },
                }
            }
            Source::Task => Readable::Jig(c::Read::Task { task }),
        };
        out.push(Request::Client(jig_client::Event::Read { handle: self.handle, read }));
    }
}

fn offset(file: Option<&File>) -> u32 {
    match file {
        Some(file) => u32::try_from(file.bytes.written()).expect("the handed file fits the client bound"),
        None => 0,
    }
}

fn answer(bytes: &[u8]) -> Option<w::HandedFileResult> {
    let mut reader = Reader::new(bytes);
    let answer = w::HandedFileAnswer::decode(&w::CEILINGS, &mut reader).ok()?;
    reader.is_empty().then_some(answer.result)
}
