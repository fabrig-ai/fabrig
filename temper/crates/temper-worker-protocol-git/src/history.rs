//! Bounded local reads of a delivery's commits (temper/docs/design/protocol/git-commit-messages.md, 1).
use crate::{invocation, sequence::Next};
use alloc::boxed::Box;
use skein_lib::{List, Writer, bytes};
use temper_worker_domain_checkout::git::{self, MESSAGE_RANGE_BYTES, MESSAGE_RANGE_COMMITS};

pub const BATCH: &[u8] = b"--batch=%(objectname) %(objecttype) %(objectsize)";
/// One full object id and LF, with one extra commit to detect overflow.
pub(crate) const RANGE_STDOUT: u32 = (MESSAGE_RANGE_COMMITS + 1) * 65;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Base { pin: git::Commit, commit: git::Commit },
    Range { base: git::Commit, commit: git::Commit },
    Batch { base: git::Commit, ids: Box<[u8]>, count: u32 },
}

pub(crate) fn after(step: &Step, code: u8, stdout: &[u8], tail: &[u8], cut: u64) -> Next {
    let next = if code == 0 {
        match step {
            Step::Base { commit, .. } => base(*commit, stdout),
            Step::Range { base, .. } => range(*base, stdout),
            Step::Batch { .. } => unreachable!("batch stdout is read as a stream"),
        }
    } else {
        None
    };
    if let Some(next) = next { next } else { crate::sequence::failed(git::Fault::Broken, tail, cut) }
}

fn base(commit: git::Commit, stdout: &[u8]) -> Option<Next> {
    let base = invocation::object(stdout.strip_suffix(b"\n")?)?;
    Some(Next::Run(invocation::Command::History(Step::Range { base, commit })))
}

fn range(base: git::Commit, stdout: &[u8]) -> Option<Next> {
    let mut count = 0_u32;
    let mut start = 0;
    for (end, byte) in stdout.iter().enumerate() {
        if *byte == b'\n' {
            invocation::object(stdout.get(start..end)?)?;
            start = end.checked_add(1)?;
            count = count.checked_add(1)?;
        }
    }
    if start != stdout.len() {
        return None;
    }
    Some(if count == 0 {
        Next::End(git::Done::CommitMessages { base, messages: Some(Box::new([])) })
    } else if count > MESSAGE_RANGE_COMMITS {
        past(base)
    } else {
        Next::Run(invocation::Command::History(Step::Batch { base, ids: Box::from(stdout), count }))
    })
}

fn past(base: git::Commit) -> Next {
    Next::End(git::Done::CommitMessages { base, messages: None })
}

/// Git's length-prefixed raw objects. Discard commit headers, then take exactly
/// the advertised number of message bytes; no message byte doubles as framing.
#[derive(Debug)]
pub(crate) struct Stream {
    base: git::Commit,
    messages: List<Box<[u8]>>,
    room: usize,
    header: List<u8>,
    phase: Phase,
}

#[derive(Debug)]
enum Phase {
    BatchHeader,
    CommitHeaders { left: u64, after_lf: bool },
    Message { left: usize, bytes: Writer },
    Separator,
    Past,
    Invalid,
}

impl Stream {
    pub(crate) fn new(base: git::Commit, count: u32) -> Self {
        // 64 hex digits, " commit ", at most 20 decimal digits.
        Self {
            base,
            messages: List::with_capacity(count),
            room: MESSAGE_RANGE_BYTES,
            header: List::with_capacity(92),
            phase: Phase::BatchHeader,
        }
    }

    pub(crate) fn feed(&mut self, mut bytes: &[u8]) {
        // Every step consumes at least one byte, unless framing or a limit ends the read.
        for _ in 0..bytes.len() {
            let Some((&byte, rest)) = bytes.split_first() else { break };
            let mut used = 1;
            self.phase = match core::mem::replace(&mut self.phase, Phase::Invalid) {
                Phase::BatchHeader if self.messages.room() == 0 => Phase::Invalid,
                Phase::BatchHeader if byte == b'\n' => {
                    let size = object_size(self.header.as_slice());
                    self.header.clear();
                    match size {
                        Some(left) if left > 0 => Phase::CommitHeaders { left, after_lf: true },
                        Some(_) | None => Phase::Invalid,
                    }
                }
                Phase::BatchHeader => {
                    if self.header.push(byte).is_ok() {
                        Phase::BatchHeader
                    } else {
                        Phase::Invalid
                    }
                }
                Phase::CommitHeaders { left, after_lf } => {
                    let left = left.checked_sub(1).expect("nonempty commit header");
                    if after_lf && byte == b'\n' {
                        self.start_message(left)
                    } else if left == 0 {
                        Phase::Invalid
                    } else {
                        Phase::CommitHeaders { left, after_lf: byte == b'\n' }
                    }
                }
                Phase::Message { left, bytes: mut message } => {
                    used = left.min(bytes.len());
                    message.put(bytes.get(..used).expect("bounded message piece")).expect("measured message");
                    let left = left.checked_sub(used).expect("piece fits");
                    if left == 0 { self.keep(message.finish()) } else { Phase::Message { left, bytes: message } }
                }
                Phase::Separator if byte == b'\n' => Phase::BatchHeader,
                Phase::Separator | Phase::Invalid => Phase::Invalid,
                Phase::Past => Phase::Past,
            };
            if self.stopped() {
                break;
            }
            bytes = if used == 1 { rest } else { bytes.get(used..).expect("consumed prefix") };
        }
    }

    fn start_message(&mut self, size: u64) -> Phase {
        let Ok(len) = usize::try_from(size) else { return Phase::Past };
        let Some(room) = self.room.checked_sub(len) else { return Phase::Past };
        self.room = room;
        if len == 0 { self.keep(Box::new([])) } else { Phase::Message { left: len, bytes: Writer::new(len) } }
    }

    fn keep(&mut self, message: Box<[u8]>) -> Phase {
        self.messages.push(message).expect("one message per batch header");
        Phase::Separator
    }

    pub(crate) fn stopped(&self) -> bool {
        match self.phase {
            Phase::Past | Phase::Invalid => true,
            Phase::BatchHeader | Phase::CommitHeaders { .. } | Phase::Message { .. } | Phase::Separator => false,
        }
    }

    pub(crate) fn finish(&self, success: bool, tail: &[u8], cut: u64) -> Next {
        match self.phase {
            Phase::Past => past(self.base),
            Phase::BatchHeader if success && self.header.is_empty() && self.messages.room() == 0 => {
                Next::End(git::Done::CommitMessages {
                    base: self.base,
                    messages: Some(Box::from(self.messages.as_slice())),
                })
            }
            Phase::BatchHeader
            | Phase::CommitHeaders { .. }
            | Phase::Message { .. }
            | Phase::Separator
            | Phase::Invalid => crate::sequence::failed(git::Fault::Broken, tail, cut),
        }
    }
}

fn object_size(header: &[u8]) -> Option<u64> {
    let split = bytes::find(header, b" ")?;
    invocation::object(header.get(..split)?)?;
    bytes::decimal(header.get(split..)?.strip_prefix(b" commit ")?)
}
