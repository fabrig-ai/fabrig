use super::{destination, prefix};
use crate::{
    jig::{
        self, FileEnd, Printed,
        call::number,
        runner::{Called, Out},
    },
    root::Limits,
};
use alloc::boxed::Box;
use jig_client::{Client, Event, Handle, Readable, Readout, contract as c};
use skein_lib::{Deadlines, Decimal, Duration, Env, Map, Queue, Time, bytes};
use temper_client_domain_forge::{forge::files, owner::Owner};
use temper_client_protocol_wire::{self as wire, v1 as w};

const RETRY: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub(super) struct Downloads {
    calls: Map<u32, Download>,
    retries: Deadlines<u32>,
}

#[derive(Debug)]
struct Download {
    called: Called,
    task: u64,
    number: u64,
    part: u32,
    handle: Option<Handle>,
    until: Time,
    // None while reading the task to explain the absence of a file answer.
    file: Option<files::Download>,
}

impl Downloads {
    pub(super) fn new(rows: u32) -> Self {
        Self { calls: Map::with_capacity(rows), retries: Deadlines::with_capacity(rows) }
    }
    pub(super) fn calls(&self) -> u32 {
        self.calls.len()
    }
    pub(super) fn next_deadline(&self) -> Option<Time> {
        self.retries.next()
    }
    pub(super) fn start(&mut self, env: &Env<Limits>, called: Called, out: &mut Queue<Out>) {
        let task = number(&called.call, 0).expect("checked task");
        let number = number(&called.call, 1).expect("checked file number");
        let id = called.call_number;
        let mut pending = Download {
            called,
            task,
            number,
            part: 0,
            handle: None,
            until: env.now.saturating_add(env.limits.tools.wait),
            file: Some(files::Download::numbered(task, number, None)),
        };
        pending.read(out);
        let _prior = self.calls.insert(id, pending).expect("reserved download");
    }
    pub(super) fn fire(&mut self, now: Time, out: &mut Queue<Out>) {
        for _ in 0..self.retries.len() {
            let Some(id) = self.retries.expire(now) else { break };
            let pending = self.calls.get_mut(&id).expect("a download holds each retry");
            if now >= pending.until {
                let printed = pending.busy();
                self.complete(id, printed, out);
            } else {
                pending.read(out);
            }
        }
    }
    pub(super) fn page(
        &mut self,
        client: &Client,
        env: &Env<Limits>,
        handle: Handle,
        page: &Readout,
        out: &mut Queue<Out>,
    ) {
        let id = prefix(handle.number);
        let Some(pending) = self.calls.get_mut(&id) else { return };
        if pending.handle != Some(handle) {
            return;
        }
        pending.handle = None;
        if *page == Readout::Jig(c::ReadResult::None(c::ReadNone::Busy)) {
            if env.now < pending.until {
                let at = env.now.saturating_add(RETRY).min(pending.until);
                self.retries.arm(id, at).expect("one retry per active download");
            } else {
                let printed = pending.busy();
                self.complete(id, printed, out);
            }
            return;
        }
        if let Some(printed) = pending.page(client, &env.limits, handle, page, out) {
            self.complete(id, printed, out);
        }
    }
    fn complete(&mut self, id: u32, printed: Printed, out: &mut Queue<Out>) {
        let pending = self.calls.remove(&id).expect("active download");
        out.push(Out::Printed { number: pending.called.number, printed });
    }
}

impl Download {
    fn read(&mut self, out: &mut Queue<Out>) {
        let handle = Handle {
            asker: Owner::Forge.asker(),
            number: (u64::from(self.called.call_number) << 32_u32) | u64::from(self.part),
        };
        self.part = self.part.checked_add(1).expect("pieces and retries within the call's wait");
        self.handle = Some(handle);
        let read =
            if let Some(file) = &self.file { file.read() } else { Readable::Jig(c::Read::Task { task: self.task }) };
        out.push(Out::Client { event: Event::Read { handle, read } });
    }
    fn page(
        &mut self,
        client: &Client,
        limits: &Limits,
        handle: Handle,
        page: &Readout,
        out: &mut Queue<Out>,
    ) -> Option<Printed> {
        let Some(file) = &mut self.file else {
            return Some(match page {
                Readout::Jig(c::ReadResult::Value(_)) => {
                    jig::render::failure(b"handed file read unavailable", self.called.json, 1)
                }
                Readout::Jig(c::ReadResult::None(_))
                | Readout::Limit
                | Readout::Family { .. }
                | Readout::NotServed { .. } => self.read_failure(client, limits, handle, page),
            });
        };
        Some(match page {
            Readout::Family { family: wire::FORGE, record: Some(record) } => match file.take(record, &w::CEILINGS) {
                files::Taken::More => {
                    self.read(out);
                    return None;
                }
                files::Taken::Whole { name, bytes } => self.whole(&name, bytes),
                files::Taken::Sha256 => self.refuse(b"handed file ", b"'s bytes don't match its SHA-256"),
                files::Taken::Dropped => {
                    let task = Decimal::of(self.task);
                    let ending = bytes::concat(&[b" of task ", task.as_bytes(), b" is no longer kept"]);
                    self.refuse(b"handed file ", &ending)
                }
                files::Taken::Unknown => {
                    let task = Decimal::of(self.task);
                    let beginning = bytes::concat(&[b"task ", task.as_bytes(), b" handed no file "]);
                    self.refuse(&beginning, b"")
                }
                files::Taken::Malformed => jig::render::failure(b"malformed handed file answer", self.called.json, 1),
                // This download has no caller bound, so Past is not expected.
                files::Taken::Disagrees | files::Taken::Past => {
                    jig::render::failure(b"malformed handed file piece", self.called.json, 1)
                }
            },
            Readout::Family { family: wire::FORGE, record: None } => {
                // The task read preserves the reason for an absent document.
                self.file = None;
                self.read(out);
                return None;
            }
            Readout::Limit | Readout::Jig(_) | Readout::Family { .. } | Readout::NotServed { .. } => {
                self.read_failure(client, limits, handle, page)
            }
        })
    }
    fn whole(&self, name: &[u8], bytes: Box<[u8]>) -> Printed {
        if let Some(path) = destination(&self.called.call) {
            let size = Decimal::of(skein_lib::len_u64(bytes.len()));
            let stdout = bytes::concat(&[b"wrote ", path, b": ", name, b", ", size.as_bytes(), b" bytes\n"]);
            Printed { file: FileEnd::Download { path: path.into(), bytes }, status: 0, stdout, stderr: Box::default() }
        } else {
            Printed { file: FileEnd::Keep, status: 0, stdout: bytes, stderr: Box::default() }
        }
    }
    fn refuse(&self, before: &[u8], after: &[u8]) -> Printed {
        let number = Decimal::of(self.number);
        jig::render::failure(&bytes::concat(&[before, number.as_bytes(), after]), self.called.json, 2)
    }
    fn busy(&self) -> Printed {
        jig::render::failure(b"busy", self.called.json, 1)
    }
    fn read_failure(&self, client: &Client, limits: &Limits, handle: Handle, page: &Readout) -> Printed {
        jig::render::read(page, client, handle, self.called.json, &limits.tools, &crate::root::SHELL_PARTS)
    }
}
