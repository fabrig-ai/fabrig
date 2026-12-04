use jig_domain_link::{OutputBegin, OutputEnd, OutputEnding, OutputPart, OutputPipe};
use skein_lib::bytes::copy_of;
use skein_lib::{Duration, List, Rng, Time, Wall, usize_of};

use crate::{JobOutput, OutputBounds};

const LABEL: &[u8] = b"command `prepare`";
const STARTED: Wall = Wall::from_nanos(1_000_000);
const ENDED: Wall = Wall::from_nanos(2_000_000);
const ENDING: OutputEnding = OutputEnding::Cancelled;
const MOST_PROCESSES: u32 = 4;
const MOST_CHUNK: u32 = 16;
const MOST_READ: usize = 48; // Three chunks at MOST_CHUNK.
const RUNS: usize = 65_536; // The wire's runs ceiling (jig/docs/design/protocol/channel/output.md, 2).

#[test]
fn drawn_reads_and_takings_tile_each_process_stream() {
    for seed in 0..super::SEEDS {
        draw(seed, true);
        draw(seed, false);
    }
}

fn drawn_u32(rng: &mut Rng, min: u32, max: u32) -> u32 {
    u32::try_from(rng.between(u64::from(min), u64::from(max))).expect("drawn within u32 bounds")
}

fn draw(seed: u64, immediate: bool) {
    let mut draws = Rng::new(seed);
    let mut taking = Rng::new(seed.rotate_left(32));
    let bounds = OutputBounds {
        chunk_bytes: drawn_u32(&mut draws, 1, MOST_CHUNK),
        head_bytes: drawn_u32(&mut draws, 0, 96),
        tail_bytes: drawn_u32(&mut draws, 0, 48),
        flush: Duration::from_nanos(draws.between(1, 9)),
    };
    let mut output = JobOutput::new(bounds);
    let mut oracle = Oracle::new(bounds, seed, immediate);
    let mut now = Time::ZERO;
    let mut storage = [0; MOST_READ];
    for _ in 0..drawn_u32(&mut draws, 2, MOST_PROCESSES) {
        oracle.streams.push(Stream::new()).expect("within the drawn process bound");
        assert_eq!(output.begin(LABEL, STARTED), oracle.streams.len(), "seed {seed}");
        oracle.step(&mut output, now, false);
        for _ in 0..draws.between(4, 20) {
            match draws.below(3) {
                0 => {
                    now = now.saturating_add(Duration::from_nanos(draws.between(0, 5)));
                    oracle.step(&mut output, now, false);
                }
                1 => oracle.step(&mut output, now, taking.chance(500)),
                2 => {
                    let len = drawn_u32(&mut draws, 0, bounds.chunk_bytes.saturating_mul(3));
                    let bytes = storage.get_mut(..usize_of(len)).expect("the read fits the fixture");
                    let pipe = if draws.chance(500) { OutputPipe::Stdout } else { OutputPipe::Stderr };
                    let index = oracle.streams.len().checked_sub(1).expect("a process started");
                    let stream = oracle.streams.get_mut(index).expect("the running process");
                    for byte in &mut *bytes {
                        *byte = u8::try_from(draws.below(256)).expect("one drawn byte");
                        stream.bytes.push((pipe, *byte)).expect("room for the reference stream");
                    }
                    output.read(pipe, bytes, now);
                    oracle.step(&mut output, now, false);
                }
                _ => unreachable!("one of three steps"),
            }
        }
        let index = oracle.streams.len().checked_sub(1).expect("a process started");
        oracle.streams.get_mut(index).expect("the running process").ended = true;
        output.end(ENDING, ENDED);
        oracle.step(&mut output, now, false);
    }
    oracle.drain(&mut output, now);
}

struct Oracle {
    bounds: OutputBounds,
    seed: u64,
    immediate: bool,
    pending: bool,
    completed: u32,
    streams: List<Stream>,
}

#[derive(Debug)]
struct Stream {
    bytes: List<(OutputPipe, u8)>,
    through: usize,
    dropped: usize,
    last_gap_end: Option<usize>,
    began: bool,
    ended: bool,
}

impl Stream {
    fn new() -> Self {
        Self { bytes: List::uncapped(), through: 0, dropped: 0, last_gap_end: None, began: false, ended: false }
    }
}

impl Oracle {
    fn new(bounds: OutputBounds, seed: u64, immediate: bool) -> Self {
        Self { bounds, seed, immediate, pending: false, completed: 0, streams: List::with_capacity(MOST_PROCESSES) }
    }

    fn take(&mut self, output: &mut JobOutput) {
        if self.pending {
            output.taken();
            self.pending = false;
        }
    }

    fn step(&mut self, output: &mut JobOutput, now: Time, take: bool) {
        if take {
            self.take(output);
        }
        while self.observe(output, now) {
            if !self.immediate {
                break;
            }
            self.take(output);
        }
    }

    fn drain(&mut self, output: &mut JobOutput, now: Time) {
        self.take(output);
        while self.observe(output, now) {
            self.take(output);
        }
        assert_eq!(self.completed, self.streams.len(), "every process told its end, seed {}", self.seed);
    }

    fn observe(&mut self, output: &mut JobOutput, now: Time) -> bool {
        let told = output.tell(now);
        let seen = told.is_some();
        if let Some((process, at, part)) = told {
            assert!(!self.pending, "two untaken records, seed {}", self.seed);
            self.record(process, at, part);
            self.pending = true;
            assert_eq!(output.tell(now), None, "more than one record in flight, seed {}", self.seed);
        }
        assert_eq!(output.told_all(), self.completed == self.streams.len(), "pending processes, seed {}", self.seed);
        seen
    }

    fn record(&mut self, process: u32, at: u64, part: OutputPart) {
        let seed = self.seed;
        let index = process.checked_sub(1).expect("processes start at one");
        assert_eq!(index, self.completed, "out of process order, seed {seed}");
        let stream = self.streams.get_mut(index).expect("the process spawned");
        let at = usize::try_from(at).expect("offset fits the drawn stream");
        assert_eq!(at, stream.through, "stream offset, process {process}, seed {seed}");
        match part {
            OutputPart::Begin(begin) => {
                assert!(!stream.began, "extra begin, seed {seed}");
                assert_eq!(begin, OutputBegin { label: copy_of(LABEL), started: STARTED }, "seed {seed}");
                stream.began = true;
            }
            OutputPart::Chunk(chunk) => {
                assert!(stream.began, "chunk before begin, seed {seed}");
                assert!(
                    !chunk.bytes.is_empty() && chunk.bytes.len() <= usize_of(self.bounds.chunk_bytes),
                    "chunk size, seed {seed}"
                );
                assert!(!chunk.runs.is_empty() && chunk.runs.len() <= RUNS, "runs bound, seed {seed}");
                let mut length: usize = 0;
                let mut previous = None;
                let mut original = stream.bytes.as_slice().get(at..).expect("offset within the copied stream").iter();
                let mut bytes = chunk.bytes.iter();
                for run in &chunk.runs {
                    assert!(run.length > 0 && Some(run.pipe) != previous, "invalid run, seed {seed}");
                    for _ in 0..run.length {
                        let byte = *bytes.next().expect("runs fit the chunk bytes");
                        assert_eq!(
                            original.next(),
                            Some(&(run.pipe, byte)),
                            "pipe or byte at {at}+{length}, seed {seed}"
                        );
                        length = length.checked_add(1).expect("drawn chunk length");
                    }
                    previous = Some(run.pipe);
                }
                assert_eq!(length, chunk.bytes.len(), "runs cover the chunk, seed {seed}");
                stream.through = at.checked_add(length).expect("drawn output length");
            }
            OutputPart::Gap(gap) => {
                assert!(stream.began && gap.bytes > 0, "missing begin or empty gap, seed {seed}");
                assert_ne!(stream.last_gap_end, Some(at), "adjacent gaps, seed {seed}");
                let lost = usize::try_from(gap.bytes).expect("gap fits the drawn stream");
                let until = at.checked_add(lost).expect("drawn output length");
                assert!(until <= usize_of(stream.bytes.len()), "gap past the read bytes, seed {seed}");
                assert!(
                    !self.immediate || at >= usize_of(self.bounds.head_bytes),
                    "gap in the head with immediate takes, seed {seed}"
                );
                stream.through = until;
                stream.last_gap_end = Some(until);
                stream.dropped = stream.dropped.checked_add(lost).expect("dropped bytes within the drawn stream");
            }
            OutputPart::End(end) => {
                assert!(stream.began && stream.ended, "end outside the process lifetime, seed {seed}");
                let read = usize_of(stream.bytes.len());
                assert_eq!(stream.through, read, "records cover the stream, seed {seed}");
                assert_eq!(
                    end,
                    OutputEnd {
                        ending: ENDING,
                        ended: ENDED,
                        read: u64::from(stream.bytes.len()),
                        dropped: u64::try_from(stream.dropped).expect("drawn bytes fit u64"),
                    },
                    "wrong end totals, seed {seed}"
                );
                let head_end = read.min(usize_of(self.bounds.head_bytes));
                let tail_at = read.saturating_sub(usize_of(self.bounds.tail_bytes)).max(head_end);
                assert!(stream.last_gap_end <= Some(tail_at), "gap in the tail, seed {seed}");
                self.completed = process;
            }
        }
    }
}
