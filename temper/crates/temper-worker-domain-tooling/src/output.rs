//! One attempt's process output (temper/docs/design/domain/worker/output.md, 2–5).

use alloc::boxed::Box;
use jig_domain_link::{
    OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use skein_lib::bytes::{copy_of, is_utf8, utf8_prefix, utf8_replaced};
use skein_lib::{Duration, List, Queue, Tail, Time, Wall, len_u64, usize_of};

#[cfg(test)]
mod tests;

const LABEL_BYTES: usize = 256;

const CHUNK_BYTES: u32 = 1_048_576;
const RUNS: u32 = 65_536;

/// The per-process bounds of the job's output.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputBounds {
    pub head_bytes: u32,
    pub tail_bytes: u32,
    pub chunk_bytes: u32,
    pub flush: Duration,
}

/// One job attempt's output, one record told at a time and processes in spawn order.
#[derive(Debug)]
pub struct JobOutput {
    bounds: OutputBounds,
    last: u32,
    awaiting: bool,
    unobserved: bool,
    running: Option<Process>,
    draining: Option<Process>,
    waiting: Queue<Process>,
}

impl JobOutput {
    /// # Panics
    /// The link must admit a nonzero chunk bound.
    #[must_use]
    pub fn new(mut bounds: OutputBounds) -> Self {
        assert!(bounds.chunk_bytes > 0, "the link admits a nonzero output chunk bound");
        bounds.chunk_bytes = bounds.chunk_bytes.min(CHUNK_BYTES);
        Self {
            bounds,
            last: 0,
            awaiting: false,
            unobserved: false,
            running: None,
            draining: None,
            waiting: Queue::uncapped(),
        }
    }

    /// Returns the process number, from one in spawn order, and queues its
    /// begin unless an earlier process has no end record.
    ///
    /// # Panics
    /// A process was already running or the attempt exhausted its process numbers.
    pub fn begin(&mut self, label: &[u8], wall: Wall) -> u32 {
        assert!(self.running.is_none(), "the previous process ended before this spawn");
        self.last = self.last.checked_add(1).expect("an attempt's process number fits u32");
        if !self.unobserved {
            let begin = OutputBegin { label: begin_label(label), started: wall };
            self.running = Some(Process::new(self.last, begin, self.bounds));
        }
        self.last
    }

    /// Adds a read from the running process, in the order it was read.
    pub fn read(&mut self, pipe: OutputPipe, bytes: &[u8], now: Time) {
        if bytes.is_empty() {
            return;
        }
        if let Some(process) = &mut self.running {
            let can_stage = !self.awaiting && self.draining.is_none() && process.can_stage();
            process.read(self.bounds, pipe, bytes, now, can_stage);
        }
    }

    /// Finishes the running process, making its remaining records available to tell.
    pub fn end(&mut self, ending: OutputEnding, wall: Wall) {
        self.finish(Ended::Known { ending, wall });
    }

    /// The pipes drained but the wait failed. Tell what remains without an end
    /// record; the link cannot take another begin after an unterminated process.
    pub fn end_unobserved(&mut self) {
        if self.running.is_some() {
            self.unobserved = true;
            self.finish(Ended::Unobserved);
        }
    }

    fn finish(&mut self, ended: Ended) {
        let Some(mut process) = self.running.take() else { return };
        process.ended = Some(ended);
        if process.unobserved_and_told() {
            return;
        }
        if self.draining.is_some() {
            self.waiting.push(process);
        } else {
            self.draining = Some(process);
        }
    }

    /// The hub took the last record told.
    pub fn taken(&mut self) {
        self.awaiting = false;
    }

    /// The next due record in process order, if none has yet to be taken.
    pub fn tell(&mut self, now: Time) -> Option<(u32, u64, OutputPart)> {
        if self.awaiting {
            return None;
        }
        let process = match &mut self.draining {
            Some(process) => process,
            None => self.running.as_mut()?,
        };
        let (at, part) = process.tell(self.bounds, now)?;
        let number = process.number;
        let last = match &part {
            OutputPart::End(_) => true,
            OutputPart::Begin(_) | OutputPart::Chunk(_) | OutputPart::Gap(_) => process.unobserved_and_told(),
        };
        if last {
            self.draining = self.waiting.pop();
        }
        self.awaiting = true;
        Some((number, at, part))
    }

    /// The running process's partial head chunk's flush time, if any.
    #[must_use]
    pub fn deadline(&self) -> Option<Time> {
        let process = self.running.as_ref()?;
        let gathering = process.gathering.as_ref()?;
        if gathering.chunk.full() || process.read >= u64::from(self.bounds.head_bytes) {
            return None;
        }
        Some(gathering.due)
    }

    /// Whether a record is with the hub. A flush cannot tell while this holds.
    #[must_use]
    pub const fn awaiting_take(&self) -> bool {
        self.awaiting
    }

    /// The last record told belongs to the hub, even if it is not yet taken.
    #[must_use]
    pub const fn told_all(&self) -> bool {
        self.running.is_none() && self.draining.is_none()
    }
}

fn begin_label(label: &[u8]) -> Box<[u8]> {
    // Include enough of the input to finish a character straddling the cut.
    let prefix = label.get(..label.len().min(LABEL_BYTES.saturating_add(3))).expect("bounded label prefix");
    if is_utf8(prefix) {
        copy_of(utf8_prefix(prefix, LABEL_BYTES))
    } else {
        let text = utf8_replaced(prefix);
        copy_of(utf8_prefix(&text, LABEL_BYTES))
    }
}

#[derive(Debug)]
struct Process {
    number: u32,
    begin: Option<OutputBegin>,
    // Due chunks from splitting one read before the caller can tell any of it.
    ready: Queue<Gathering>,
    gathering: Option<Gathering>,
    tail: MarkedTail,
    ended: Option<Ended>,
    read: u64,
    through: u64,
    dropped: u64,
}

#[derive(Debug)]
struct Gathering {
    at: u64,
    due: Time,
    chunk: Chunk,
}

#[derive(Clone, Copy, Debug)]
enum Ended {
    Known { ending: OutputEnding, wall: Wall },
    Unobserved,
}

impl Process {
    fn new(number: u32, begin: OutputBegin, bounds: OutputBounds) -> Self {
        Self {
            number,
            begin: Some(begin),
            ready: Queue::with_capacity(bounds.head_bytes),
            gathering: None,
            tail: MarkedTail::new(bounds.tail_bytes),
            ended: None,
            read: 0,
            through: 0,
            dropped: 0,
        }
    }

    fn unobserved_and_told(&self) -> bool {
        match self.ended {
            Some(Ended::Unobserved) => self.begin.is_none() && self.through == self.read,
            Some(Ended::Known { .. }) | None => false,
        }
    }

    fn can_stage(&self) -> bool {
        if self.begin.is_some() || !self.ready.is_empty() {
            return false;
        }
        // If a full chunk or a gap already waits, only its tell reopens room.
        match &self.gathering {
            Some(gathering) => self.through == gathering.at && !gathering.chunk.full(),
            None => self.through == self.read,
        }
    }

    fn read(&mut self, bounds: OutputBounds, pipe: OutputPipe, bytes: &[u8], now: Time, can_stage: bool) {
        let head_room = u64::from(bounds.head_bytes).saturating_sub(self.read);
        let head_room = usize::try_from(head_room).expect("head room bounded by a u32");
        let (head, tail) = bytes.split_at_checked(head_room.min(bytes.len())).expect("split within the read");
        self.read_head(bounds, pipe, head, now, can_stage);
        self.tail.put(pipe, tail);
        self.read = self.read.checked_add(len_u64(bytes.len())).expect("process output length fits u64");
    }

    fn read_head(&mut self, bounds: OutputBounds, pipe: OutputPipe, mut bytes: &[u8], now: Time, can_stage: bool) {
        let mut at = self.read;
        // A read adds one run to the gathering chunk, then fills fresh chunks of one pipe.
        let pieces = bytes.len().div_ceil(usize_of(bounds.chunk_bytes));
        for _ in 0..=pieces {
            if bytes.is_empty() {
                break;
            }
            if let Some(gathering) = &self.gathering
                && (gathering.chunk.full() || (can_stage && now >= gathering.due))
            {
                if !can_stage {
                    break;
                }
                let ready = self.gathering.take().expect("there is a due chunk to stage");
                self.ready.push(ready);
            }
            if self.gathering.is_none() {
                self.gathering = Some(Gathering {
                    at,
                    due: now.saturating_add(bounds.flush),
                    chunk: Chunk::new(bounds.chunk_bytes),
                });
            }
            let gathering = self.gathering.as_mut().expect("this read has a gathering chunk");
            let count = gathering.chunk.room().min(bytes.len());
            let (put, rest) = bytes.split_at_checked(count).expect("put within the read");
            gathering.chunk.put(pipe, put);
            at = at.checked_add(len_u64(count)).expect("process output offset fits u64");
            bytes = rest;
        }
    }

    fn tell(&mut self, bounds: OutputBounds, now: Time) -> Option<(u64, OutputPart)> {
        if let Some(begin) = self.begin.take() {
            return Some((0, OutputPart::Begin(begin)));
        }
        if let Some(ready) = self.ready.iter().next() {
            if let Some(gap) = self.gap(ready.at) {
                return Some(gap);
            }
            let ready = self.ready.pop().expect("the staged head chunk");
            return Some(self.chunk(ready.chunk));
        }
        if let Some(gathering) = &self.gathering {
            let at = gathering.at;
            let due = gathering.chunk.full()
                || now >= gathering.due
                || self.read >= u64::from(bounds.head_bytes)
                || self.ended.is_some();
            if let Some(gap) = self.gap(at) {
                return Some(gap);
            }
            if due {
                let gathering = self.gathering.take().expect("the due head chunk");
                return Some(self.chunk(gathering.chunk));
            }
            return None;
        }
        if let Some(ended) = self.ended {
            return self.tell_end(bounds.chunk_bytes, ended);
        }
        // A new head chunk will separate this gap from any later loss. Past the
        // head, keep the gap open until the position of the final tail is known.
        if self.read < u64::from(bounds.head_bytes) {
            return self.gap(self.read);
        }
        None
    }

    fn gap(&mut self, until: u64) -> Option<(u64, OutputPart)> {
        let at = self.through;
        let bytes = until.checked_sub(at).expect("output offsets advance");
        if bytes == 0 {
            return None;
        }
        self.through = until;
        self.dropped = self.dropped.checked_add(bytes).expect("gaps within the process output length");
        Some((at, OutputPart::Gap(OutputGap { bytes })))
    }

    fn chunk(&mut self, chunk: Chunk) -> (u64, OutputPart) {
        let at = self.through;
        self.through = at.checked_add(u64::from(chunk.bytes.len())).expect("chunk within the process output length");
        (at, OutputPart::Chunk(chunk.finish()))
    }

    fn tell_end(&mut self, chunk_bytes: u32, ended: Ended) -> Option<(u64, OutputPart)> {
        let tail_at = self.read.checked_sub(u64::from(self.tail.bytes.len())).expect("tail within the stream");
        if self.through < tail_at {
            return self.gap(tail_at);
        }
        if self.through < self.read {
            let index = self.through.checked_sub(tail_at).expect("the gap before the tail was told");
            let index = u32::try_from(index).expect("offset within the tail's bound");
            let chunk = self.tail.chunk(index, chunk_bytes);
            return Some(self.chunk(chunk));
        }
        match ended {
            Ended::Known { ending, wall } => {
                let end = OutputEnd { ending, ended: wall, read: self.read, dropped: self.dropped };
                Some((self.read, OutputPart::End(end)))
            }
            Ended::Unobserved => None,
        }
    }
}

/// The two rings advance together, marking every retained byte with its pipe.
#[derive(Debug)]
struct MarkedTail {
    bytes: Tail,
    pipes: Tail,
}

impl MarkedTail {
    fn new(capacity: u32) -> Self {
        Self { bytes: Tail::with_capacity(capacity), pipes: Tail::with_capacity(capacity) }
    }

    fn put(&mut self, pipe: OutputPipe, bytes: &[u8]) {
        let start = bytes.len().saturating_sub(usize_of(self.bytes.capacity()));
        let keep = bytes.get(start..).expect("tail suffix within the read");
        let mark = match pipe {
            OutputPipe::Stdout => 0,
            OutputPipe::Stderr => 1,
        };
        self.bytes.put(keep);
        for _ in keep {
            self.pipes.push(mark);
        }
    }

    fn chunk(&self, from: u32, capacity: u32) -> Chunk {
        let mut chunk = Chunk::new(capacity);
        let until = from.saturating_add(capacity).min(self.bytes.len());
        for index in from..until {
            let mark = *self.pipes.get(index).expect("every tail byte has a pipe");
            let pipe = if mark == 0 { OutputPipe::Stdout } else { OutputPipe::Stderr };
            let byte = *self.bytes.get(index).expect("offset within the tail");
            chunk.put(pipe, &[byte]);
            if chunk.full() {
                break;
            }
        }
        chunk
    }
}

/// A chunk under construction; all bytes in a put are from one pipe.
#[derive(Debug)]
struct Chunk {
    bytes: List<u8>,
    runs: List<OutputRun>,
}

impl Chunk {
    fn new(capacity: u32) -> Self {
        Self { bytes: List::with_capacity(capacity), runs: List::with_capacity(capacity.min(RUNS)) }
    }

    fn room(&self) -> usize {
        usize_of(self.bytes.room())
    }

    fn put(&mut self, pipe: OutputPipe, bytes: &[u8]) {
        assert!(!bytes.is_empty() && bytes.len() <= self.room(), "the chunk has room for this run");
        let length = u32::try_from(bytes.len()).expect("put within the chunk bound");
        let mut merged = false;
        if let Some(last) = self.runs.len().checked_sub(1) {
            let run = self.runs.get_mut(last).expect("the chunk has its last run");
            if run.pipe == pipe {
                run.length = run.length.checked_add(length).expect("run within the chunk bound");
                merged = true;
            }
        }
        if !merged {
            self.runs.push(OutputRun { pipe, length }).expect("room for a different pipe");
        }
        for byte in bytes {
            self.bytes.push(*byte).expect("room for the run's bytes");
        }
    }

    fn full(&self) -> bool {
        self.bytes.room() == 0 || self.runs.room() == 0
    }

    fn finish(self) -> OutputChunk {
        OutputChunk { bytes: self.bytes.into_boxed(), runs: self.runs.into_boxed() }
    }
}
