//! Read one handed file whole before asking the host to save it (chat/files.md, 3 and 5).
use super::{FILE_BYTES, Saved};
use crate::{
    Limits,
    forge::{
        self,
        files::{self, Taken},
    },
    pages::Request,
};
use alloc::boxed::Box;
use jig_client::{Handle, Readout, contract as c};
use skein_lib::{Duration, Env, Queue, Time};
use temper_client_protocol_wire::{self as wire, v1 as w};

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

/// Busy reads retry at the same offset, with a fresh delay after each fitting piece.
#[derive(Debug)]
pub struct DownloadBackoff(Duration);

impl Default for DownloadBackoff {
    fn default() -> Self {
        Self(crate::pages::activity::READ_FIRST)
    }
}

impl DownloadBackoff {
    #[must_use]
    pub fn busy(&mut self, now: Time) -> Time {
        let at = now.saturating_add(self.0);
        self.0 = self.0.saturating_mul(2).min(crate::pages::activity::READ_MOST);
        at
    }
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
    number: u64,
    name: Box<[u8]>,
    size: u32,
    download: files::Download,
    wait: DownloadBackoff,
    retry_at: Option<Time>,
}

impl Download {
    pub(in crate::pages::chat) const fn new() -> Self {
        Self { state: State::Idle, notice: None }
    }

    pub(super) const fn progress(&self) -> Option<DownloadProgress> {
        match &self.state {
            State::Idle => None,
            State::Reading(read) => Some(DownloadProgress::Reading {
                number: read.number,
                received: read.download.taken(),
                size: read.size,
            }),
            State::Saving { number, .. } => Some(DownloadProgress::Saving { number: *number }),
        }
    }

    pub(super) fn name(&self) -> Option<&[u8]> {
        match &self.state {
            State::Idle => None,
            State::Reading(read) => Some(&read.name),
            State::Saving { name, .. } => Some(name),
        }
    }

    pub(super) fn notice(&self) -> Option<&DownloadNotice> {
        self.notice.as_ref()
    }

    pub(super) fn start(&mut self, task: u64, file: &w::HandedFileLine, next: &mut u64, out: &mut Queue<Request>) {
        let State::Idle = self.state else { return };
        let Some(download) = files::Download::listed(task, file, Some(FILE_BYTES)) else {
            self.failed(file.name.clone(), DownloadFailure::Past);
            return;
        };
        self.notice = None;
        let read = Reading {
            handle: super::super::handle(*next),
            number: file.number,
            name: file.name.clone(),
            size: file.size,
            download,
            wait: DownloadBackoff::default(),
            retry_at: None,
        };
        *next = next.checked_add(1).expect("chat handles fit");
        read.ask(out);
        self.state = State::Reading(read);
    }

    pub(in crate::pages::chat) const fn next_deadline(&self) -> Option<Time> {
        match &self.state {
            State::Reading(read) => read.retry_at,
            State::Idle | State::Saving { .. } => None,
        }
    }

    pub(in crate::pages::chat) fn fire(&mut self, now: Time, out: &mut Queue<Request>) {
        if let State::Reading(read) = &mut self.state
            && let Some(at) = read.retry_at
            && at <= now
        {
            read.retry_at = None;
            read.ask(out);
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
                read.retry_at = Some(read.wait.busy(env.now));
                self.state = State::Reading(read);
                return;
            }
            Readout::Family { family: wire::FORGE, record: Some(record) } => {
                let taken = match forge::wire_limits(&env.limits.forge) {
                    Some(limits) => read.download.take(record, &limits),
                    None => Taken::Malformed,
                };
                match taken {
                    Taken::More => {
                        read.wait = DownloadBackoff::default();
                        read.ask(out);
                        self.state = State::Reading(read);
                        return;
                    }
                    Taken::Whole { name, bytes } => {
                        let number = read.number;
                        out.push(Request::Save { task, number, name, bytes });
                        self.state = State::Saving { number, name: read.name };
                        return;
                    }
                    Taken::Past => DownloadFailure::Past,
                    Taken::Dropped => DownloadFailure::Dropped,
                    Taken::Unknown => DownloadFailure::Unknown,
                    Taken::Malformed => DownloadFailure::Malformed,
                    Taken::Disagrees => DownloadFailure::Disagrees,
                    Taken::Sha256 => DownloadFailure::Sha256,
                }
            }
            Readout::Family { family: wire::FORGE, record: None }
            | Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)) => DownloadFailure::Unknown,
            Readout::Jig(c::ReadResult::None(c::ReadNone::Unreachable)) => DownloadFailure::Lost,
            Readout::NotServed { .. } | Readout::Jig(_) | Readout::Family { .. } => DownloadFailure::Unavailable,
        };
        self.failed(read.name, why);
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
    fn ask(&self, out: &mut Queue<Request>) {
        out.push(Request::Client(jig_client::Event::Read { handle: self.handle, read: self.download.read() }));
    }
}
