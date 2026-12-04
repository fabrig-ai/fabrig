//! Job output held for the engine (jig/docs/design/protocol/channel/output.md, 3–4).

use crate::{Hub, LinkUp, Request, ToJob};
use jig_domain_link::{Output, OutputPart};
use skein_lib::{Queue, Token, length};

// protocol/channel/output.md, 4: a largest end needs 67 bytes with its frame header.
const OVERHEAD: u64 = 67;
const RUN_BYTES: u64 = 8;
const LABEL_BYTES: usize = 256;
const CHUNK_BYTES: usize = 1_048_576;
const CHUNK_RUNS: usize = 65_536;

#[derive(Debug)]
struct Waiting {
    process: u32,
    at: u64,
    part: OutputPart,
    bytes: u64,
}

/// One attempt's numbered, unkept suffix and at most one unnumbered record.
#[derive(Debug)]
pub(crate) struct Records {
    held: Queue<Output>,
    waiting: Option<Waiting>,
    bytes: u64,
    last: u32,
}

impl Records {
    pub(crate) fn new(room: u64) -> Self {
        let count = u32::try_from(room.div_euclid(OVERHEAD)).unwrap_or(u32::MAX);
        // One extra can be taken when the job goes away, or when nothing is held.
        Self { held: Queue::with_capacity(count.saturating_add(1)), waiting: None, bytes: 0, last: 0 }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub(crate) fn get(&self, number: u32) -> Option<Output> {
        let first = self.held.iter().next()?.number;
        let index = number.checked_sub(first)?;
        self.held.iter().nth(length::usize_of(index)).cloned()
    }

    pub(crate) fn told(
        &mut self,
        process: u32,
        at: u64,
        part: OutputPart,
        room: u64,
        names: Names,
        out: &mut Queue<Request>,
    ) {
        if self.waiting.is_some() {
            // The capability must wait for OutputTaken before telling another record.
            return;
        }
        if !fits_wire(&part) {
            taken(names.owner, out);
            return;
        }
        let bytes = price(&part);
        self.waiting = Some(Waiting { process, at, part, bytes });
        self.admit(room, false, names, out);
    }

    pub(crate) fn admit(&mut self, room: u64, gone: bool, names: Names, out: &mut Queue<Request>) {
        let Some(waiting) = &self.waiting else { return };
        let bytes = self.bytes.checked_add(waiting.bytes).expect("u32 records of bounded size fit in u64 bytes");
        if !gone && !self.held.is_empty() && bytes > room {
            return;
        }
        let Waiting { process, at, part, .. } = self.waiting.take().expect("waiting record");
        self.last = self.last.checked_add(1).expect("output number fits the job lifetime");
        let output = Output { number: self.last, process, at, part };
        let up = up(names.run, names.attempt, &output);
        self.held.push(output);
        self.bytes = bytes;
        out.push(Request::Up(up));
        taken(names.owner, out);
    }

    pub(crate) fn acknowledge(&mut self, number: u32) {
        for _ in 0..self.held.len() {
            let first = self.held.iter().next().expect("unprocessed record");
            if first.number > number {
                break;
            }
            let record = self.held.pop().expect("first record is held");
            self.bytes = self.bytes.checked_sub(price(&record.part)).expect("the record's bytes were held");
        }
    }
}

pub(crate) struct Names {
    pub(crate) owner: Token,
    pub(crate) run: Token,
    pub(crate) attempt: Token,
}

fn fits_wire(part: &OutputPart) -> bool {
    match part {
        OutputPart::Begin(begin) => begin.label.len() <= LABEL_BYTES,
        OutputPart::Chunk(chunk) => chunk.bytes.len() <= CHUNK_BYTES && chunk.runs.len() <= CHUNK_RUNS,
        OutputPart::Gap(_) | OutputPart::End(_) => true,
    }
}

fn price(part: &OutputPart) -> u64 {
    let (body, runs) = match part {
        OutputPart::Begin(begin) => (begin.label.len(), 0),
        OutputPart::Chunk(chunk) => (chunk.bytes.len(), chunk.runs.len()),
        OutputPart::Gap(_) | OutputPart::End(_) => (0, 0),
    };
    let run_bytes = length::len_u64(runs).checked_mul(RUN_BYTES).expect("bounded output run count");
    let body_bytes = length::len_u64(body).checked_add(run_bytes).expect("bounded output body and runs");
    body_bytes.checked_add(OVERHEAD).expect("bounded output record")
}

fn taken(owner: Token, out: &mut Queue<Request>) {
    out.push(Request::Job(ToJob::OutputTaken { owner }));
}

fn up(run: Token, attempt: Token, output: &Output) -> LinkUp {
    LinkUp::Output { run, attempt, output: output.clone() }
}

pub(crate) fn retained(hub: &Hub) -> u64 {
    let mut count = 0_u64;
    for (_, id) in &hub.names {
        let entry = hub.hosted.get(*id).expect("named attempt");
        if let Some(job) = &entry.job {
            count = count.checked_add(u64::from(job.output.held.len())).expect("u32 records per u32 slots");
        }
    }
    count
}

pub(crate) fn at(hub: &Hub, mut index: u64) -> Option<LinkUp> {
    for (_, id) in &hub.names {
        let entry = hub.hosted.get(*id).expect("named attempt");
        let Some(job) = &entry.job else { continue };
        let records = &job.output.held;
        match index.checked_sub(u64::from(records.len())) {
            Some(rest) => index = rest,
            None => {
                let offset = u32::try_from(index).expect("index is inside the queue");
                let output = records.iter().nth(length::usize_of(offset)).expect("retained output");
                return Some(up(entry.run, entry.attempt, output));
            }
        }
    }
    None
}
