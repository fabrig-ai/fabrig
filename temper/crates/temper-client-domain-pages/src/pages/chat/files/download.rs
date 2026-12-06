//! Read one handed file whole before asking the host to save it (chat/files.md, 3 and 5).
use super::{FILE_BYTES, PIECE, Saved};
use crate::{Limits, forge, pages::Request};
use alloc::boxed::Box;
use jig_client::{Family, Handle, Readable, Readout, contract as c};
use skein_lib::{Duration, Env, Queue, Reader, Time, bytes, sha256, usize_of};
use temper_client_protocol_wire::{self as wire, v1 as w};
use w::Record;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadProgress {
    Reading { number: u64, received: u32, size: u32 },
    Saving { number: u64 },
}

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadNotice {
    NotRead { name: Box<[u8]>, why: DownloadFailure },
    Saved { name: Box<[u8]>, saved: Saved },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadFailure {
    Past,
    Dropped,
    Unknown,
    Malformed,
    Disagrees,
    Sha256,
    Lost,
    Unavailable,
}

#[derive(Debug)]
pub(in crate::pages::chat) struct Download {
    state: State,
    notice: Option<DownloadNotice>,
}

#[derive(Debug)]
enum State {
    Idle,
    Reading(Reading),
    Saving { number: u64, name: Box<[u8]> },
}

#[derive(Debug)]
struct Reading {
    handle: Handle,
    file: w::HandedFileLine,
    bytes: Box<[u8]>,
    from: u32,
    wait: Duration,
    retry_at: Option<Time>,
}

impl Download {
    pub(in crate::pages::chat) const fn new() -> Self {
        Self { state: State::Idle, notice: None }
    }

    pub(super) const fn progress(&self) -> Option<DownloadProgress> {
        match &self.state {
            State::Idle => None,
            State::Reading(read) => {
                Some(DownloadProgress::Reading { number: read.file.number, received: read.from, size: read.file.size })
            }
            State::Saving { number, .. } => Some(DownloadProgress::Saving { number: *number }),
        }
    }

    pub(super) fn notice(&self) -> Option<&DownloadNotice> {
        self.notice.as_ref()
    }

    pub(super) fn start(&mut self, task: u64, file: &w::HandedFileLine, next: &mut u64, out: &mut Queue<Request>) {
        let State::Idle = self.state else { return };
        if file.size > FILE_BYTES {
            self.failed(file.name.clone(), DownloadFailure::Past);
            return;
        }
        self.notice = None;
        let read = Reading {
            handle: super::super::handle(*next),
            file: file.clone(),
            bytes: bytes::zeroed(usize_of(file.size)),
            from: 0,
            wait: crate::pages::activity::READ_FIRST,
            retry_at: None,
        };
        *next = next.checked_add(1).expect("chat handles fit");
        read.ask(task, out);
        self.state = State::Reading(read);
    }

    pub(in crate::pages::chat) const fn next_deadline(&self) -> Option<Time> {
        match &self.state {
            State::Reading(read) => read.retry_at,
            State::Idle | State::Saving { .. } => None,
        }
    }

    pub(in crate::pages::chat) fn fire(&mut self, task: u64, now: Time, out: &mut Queue<Request>) {
        if let State::Reading(read) = &mut self.state
            && let Some(at) = read.retry_at
            && at <= now
        {
            read.retry_at = None;
            read.ask(task, out);
        }
    }

    pub(in crate::pages::chat) fn leave(&self, out: &mut Queue<Request>) {
        if let State::Reading(read) = &self.state {
            super::super::unwatch(read.handle, out);
        }
    }

    pub(super) fn waits_for(&self, handle: Handle) -> bool {
        match &self.state {
            State::Reading(read) => read.handle == handle && read.retry_at.is_none(),
            State::Idle | State::Saving { .. } => false,
        }
    }

    pub(super) fn page(&mut self, task: u64, env: &Env<Limits>, page: &Readout, out: &mut Queue<Request>) {
        let State::Reading(mut read) = core::mem::replace(&mut self.state, State::Idle) else {
            unreachable!("reply for the current read");
        };
        let why = match page {
            Readout::Limit | Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)) => {
                read.retry_at = Some(env.now.saturating_add(read.wait));
                read.wait = read.wait.saturating_mul(2).min(crate::pages::activity::READ_MOST);
                self.state = State::Reading(read);
                return;
            }
            Readout::Family { family: wire::FORGE, record: Some(record) } => match result(record, env.limits.forge) {
                Some(w::HandedFileResult::Piece(piece)) => {
                    self.piece(task, read, piece, out);
                    return;
                }
                Some(w::HandedFileResult::Dropped) => DownloadFailure::Dropped,
                Some(w::HandedFileResult::Unknown) => DownloadFailure::Unknown,
                None => DownloadFailure::Malformed,
            },
            Readout::Family { family: wire::FORGE, record: None }
            | Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) => DownloadFailure::Unknown,
            Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)) => DownloadFailure::Lost,
            Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => DownloadFailure::Unavailable,
        };
        self.failed(read.file.name, why);
    }

    fn piece(&mut self, task: u64, mut read: Reading, piece: w::HandedFilePiece, out: &mut Queue<Request>) {
        if !read.add(piece) {
            self.failed(read.file.name, DownloadFailure::Disagrees);
            return;
        }
        if read.from != read.file.size {
            read.wait = crate::pages::activity::READ_FIRST;
            read.ask(task, out);
            self.state = State::Reading(read);
            return;
        }
        if sha256::digest(&read.bytes) != read.file.sha256 {
            self.failed(read.file.name, DownloadFailure::Sha256);
            return;
        }
        let number = read.file.number;
        out.push(Request::Save { task, number, name: read.file.name.clone(), bytes: read.bytes });
        self.state = State::Saving { number, name: read.file.name };
    }

    pub(super) fn saved(&mut self, number: u64, saved: Saved) -> bool {
        let State::Saving { number: waiting, name } = &self.state else { return false };
        if number != *waiting {
            return false;
        }
        self.notice = Some(DownloadNotice::Saved { name: name.clone(), saved });
        self.state = State::Idle;
        true
    }

    fn failed(&mut self, name: Box<[u8]>, why: DownloadFailure) {
        self.notice = Some(DownloadNotice::NotRead { name, why });
    }
}

impl Reading {
    fn ask(&self, task: u64, out: &mut Queue<Request>) {
        let read = w::Read::HandedFile(w::HandedFileRead { task, number: self.file.number, from: self.from });
        out.push(Request::Client(jig_client::Event::Read {
            handle: self.handle,
            read: Readable::Family {
                scope: c::Scope::Deployment,
                window: c::Window { rows: 1, after: None },
                record: Family {
                    family: wire::FORGE,
                    version: wire::CLIENT_VERSION,
                    bytes: wire::reading(&w::Reading { read }),
                },
            },
        }));
    }

    fn add(&mut self, piece: w::HandedFilePiece) -> bool {
        if piece.name != self.file.name
            || piece.size != self.file.size
            || piece.sha256 != self.file.sha256
            || piece.from != self.from
        {
            return false;
        }
        let end = self.from.saturating_add(PIECE).min(self.file.size);
        let Some(slot) = self.bytes.get_mut(usize_of(self.from)..usize_of(end)) else { return false };
        if slot.len() != piece.bytes.len() {
            return false;
        }
        for (byte, received) in slot.iter_mut().zip(piece.bytes.iter()) {
            *byte = *received;
        }
        self.from = end;
        true
    }
}

fn result(bytes: &[u8], limits: forge::Limits) -> Option<w::HandedFileResult> {
    let mut reader = Reader::new(bytes);
    let answer = w::HandedFileAnswer::decode(&forge::wire_limits(&limits)?, &mut reader).ok()?;
    if reader.is_empty() { Some(answer.result) } else { None }
}
