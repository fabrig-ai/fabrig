//! A test job capability that reports one scripted record per hand-off
//! (jig/docs/design/protocol/channel/output.md, 3).
use alloc::boxed::Box;
use jig_domain_host::{FromJob, JobEnd, ToJob};
use jig_domain_link::{
    JobBound, JobKind, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use skein_lib::{Duration, Map, Token, Wall};

pub const BOUND: JobBound = JobBound { kind: JobKind(7), spec: 8, result: 32, deadline: Duration::from_secs(60) };
const RESULT: &[u8] = b"script complete";

#[derive(Debug)]
struct Script {
    records: Box<[u8]>,
    next: usize,
    waiting: bool,
}

#[derive(Debug)]
pub(crate) struct Jobs(Map<Token, Script>);

impl Jobs {
    pub(crate) fn new(slots: u32) -> Self {
        Self(Map::with_capacity(slots))
    }

    pub(crate) fn receive(&mut self, job: ToJob) -> Option<FromJob> {
        match job {
            ToJob::Run { owner, kind, spec, .. }
                if kind == BOUND.kind && !spec.is_empty() && spec.len() <= skein_lib::length::usize_of(BOUND.spec) =>
            {
                for &code in &spec {
                    if !(1..=8).contains(&code) {
                        return Some(FromJob::StartRefused { owner, why: b"unknown script byte".as_slice().into() });
                    }
                }
                self.0.insert(owner, Script { records: spec, next: 0, waiting: false }).expect("hosted job fits");
                Some(FromJob::Started { owner })
            }
            ToJob::OutputTaken { owner } => {
                self.0.get_mut(&owner).expect("taken output belongs to a scripted job").waiting = false;
                None
            }
            stop @ ToJob::Stop { owner } => {
                self.0.remove(&owner);
                stop.refused()
            }
            run @ ToJob::Run { .. } => run.refused(),
        }
    }

    pub(crate) fn ready(&self) -> Option<Token> {
        for (owner, script) in &self.0 {
            if !script.waiting {
                return Some(*owner);
            }
        }
        None
    }

    /// Advance only on a worker pass, not recursively from `OutputTaken`.
    pub(crate) fn tell(&mut self, owner: Token) -> Option<FromJob> {
        let script = self.0.get_mut(&owner).expect("ready script");
        if let Some(&code) = script.records.get(script.next) {
            script.next = script.next.checked_add(1).expect("script bound");
            script.waiting = true;
            let (process, at, part) = record(code);
            Some(FromJob::Output { owner, process, at, part })
        } else {
            self.0.remove(&owner);
            None
        }
    }
}

pub(crate) fn finished(owner: Token) -> FromJob {
    FromJob::Ended { owner, end: JobEnd::Finished { result: RESULT.into(), delivery: None } }
}

// Each byte in the opaque job spec names one fixture record. The test owns the
// labels, offsets, pipe runs and times; the hub sees ordinary job output.
fn record(code: u8) -> (u32, u64, OutputPart) {
    use OutputPipe::{Stderr, Stdout};
    match code {
        1 => (1, 0, begin(b"compile", 10)),
        2 => (1, 0, chunk(b"out!", [OutputRun { pipe: Stdout, length: 3 }, OutputRun { pipe: Stderr, length: 1 }])),
        3 => (1, 4, chunk(b"err+", [OutputRun { pipe: Stderr, length: 3 }, OutputRun { pipe: Stdout, length: 1 }])),
        4 => (1, 8, OutputPart::Gap(OutputGap { bytes: 5 })),
        5 => (1, 13, end(20, 13, 5)),
        6 => (2, 0, begin(b"verify", 30)),
        7 => (2, 0, chunk(b"ok?", [OutputRun { pipe: Stdout, length: 2 }, OutputRun { pipe: Stderr, length: 1 }])),
        8 => (2, 3, end(40, 3, 0)),
        0 | 9..=u8::MAX => unreachable!("checked script byte"),
    }
}

fn begin(label: &[u8], started: u64) -> OutputPart {
    OutputPart::Begin(OutputBegin { label: label.into(), started: wall_ms(started) })
}

fn chunk(bytes: &[u8], runs: [OutputRun; 2]) -> OutputPart {
    OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs: Box::new(runs) })
}

fn wall_ms(ms: u64) -> Wall {
    Wall::from_nanos(Duration::from_millis(ms).as_nanos())
}

fn end(ended: u64, read: u64, dropped: u64) -> OutputPart {
    OutputPart::End(OutputEnd { ending: OutputEnding::Exited { code: 0 }, ended: wall_ms(ended), read, dropped })
}
