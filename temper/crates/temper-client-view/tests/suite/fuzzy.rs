//! Seeded chunk and run cuts in the job output text (temper/docs/design/client/pages/task-output.md, 8).
#![expect(clippy::disallowed_types, reason = "the test collects complete byte streams and decodes them with std")]
use jig_client::contract as c;
use jig_client::output::{Line, lines};
use skein_lib::{List, Rng};

mod density;

mod how;
mod tasks;
const SEEDS: u64 = 32;
const CUTS_PER_STREAM: u32 = 4;
const FRAGMENTS_PER_STREAM: u32 = 96;
const ARBITRARY_BYTE_ODDS: u64 = 8; // One in eight fragments is a free byte.
const BYTE_VALUES: u64 = 256;
const CHUNK_BYTES: u64 = 17;
const RUN_BYTES: u64 = 7;
// Two-, three- and four-byte scalars, invalid starts and prefixes, and controls.
const FRAGMENTS: &[&[u8]] = &[
    b"plain",
    "é".as_bytes(),
    "木".as_bytes(),
    "🔧".as_bytes(),
    b"\xff",
    b"\xa9",
    b"\xe2\x82",
    b"\xed\xa0\x80",
    b"\xf4\x90\x80\x80",
    b"\n",
    b"\t",
    b"\r",
    b"\x1b[31m",
    b"\0",
    b"\x7f",
    b"\xc2\x85",
];

#[test]
fn split_output_matches_whole_stream_decoding_for_each_pipe() {
    for seed in 1..=SEEDS {
        let mut rng = Rng::new(seed);
        let bytes = stream(&mut rng);
        for cut in 0..CUTS_PER_STREAM {
            let (records, source) = split(&bytes, &mut rng);
            let text = lines(&records);
            let rendered = rejoin(&text).expect("a stream of chunks draws only text lines");
            assert_eq!(rendered.stdout, whole(&source.stdout).as_bytes(), "stdout, seed {seed}, cut {cut}");
            assert_eq!(rendered.stderr, whole(&source.stderr).as_bytes(), "stderr, seed {seed}, cut {cut}");
        }
    }
}

fn stream(rng: &mut Rng) -> Box<[u8]> {
    let mut bytes = Vec::new();
    for _ in 0..FRAGMENTS_PER_STREAM {
        if rng.below(ARBITRARY_BYTE_ODDS) == 0 {
            bytes.push(u8::try_from(rng.below(BYTE_VALUES)).expect("drawn byte"));
        } else {
            let index = rng.below(u64::try_from(FRAGMENTS.len()).expect("fragment count fits"));
            let fragment = FRAGMENTS.get(usize::try_from(index).expect("fragment index fits")).expect("drawn fragment");
            bytes.extend_from_slice(fragment);
        }
    }
    bytes.into_boxed_slice()
}

fn split(bytes: &[u8], rng: &mut Rng) -> (Box<[c::OutputRecord]>, Pipes) {
    let mut records = Vec::new();
    let mut source = Pipes::empty();
    let mut rest = bytes;
    while !rest.is_empty() {
        let at = bytes.len().checked_sub(rest.len()).expect("the rest is a suffix of the stream");
        let (chunk, later) = cut(rest, rng, CHUNK_BYTES);
        rest = later;
        let mut runs = List::with_capacity(u32::try_from(chunk.len()).expect("chunk size fits"));
        let mut unassigned = chunk;
        while !unassigned.is_empty() {
            let (run, after) = cut(unassigned, rng, RUN_BYTES);
            unassigned = after;
            let pipe = if rng.below(2) == 0 { c::OutputPipe::Stdout } else { c::OutputPipe::Stderr };
            source.append(pipe, run);
            let length = u32::try_from(run.len()).expect("run length fits");
            runs.push(c::OutputRun { pipe, length }).expect("at most one run per byte");
        }
        records.push(c::OutputRecord {
            at: u64::try_from(at).expect("stream offset fits"),
            part: c::OutputPart::Chunk(c::OutputChunk { bytes: chunk.into(), runs }),
        });
    }
    (records.into_boxed_slice(), source)
}

fn cut<'a>(bytes: &'a [u8], rng: &mut Rng, bound: u64) -> (&'a [u8], &'a [u8]) {
    let size = rng.below(bound).saturating_add(1);
    let count = usize::try_from(size).expect("drawn size fits");
    bytes.split_at_checked(count.min(bytes.len())).expect("cut inside the stream")
}

struct Pipes {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Pipes {
    fn empty() -> Self {
        Self { stdout: Vec::new(), stderr: Vec::new() }
    }

    fn append(&mut self, pipe: c::OutputPipe, bytes: &[u8]) {
        match pipe {
            c::OutputPipe::Stdout => self.stdout.extend_from_slice(bytes),
            c::OutputPipe::Stderr => self.stderr.extend_from_slice(bytes),
        }
    }
}

fn rejoin(lines: &[Line]) -> Option<Pipes> {
    let mut joined = Pipes::empty();
    for line in lines {
        match line {
            Line::Text { runs, line_feed } => {
                for run in runs.as_ref() {
                    joined.append(run.pipe, &run.text);
                }
                if let Some(pipe) = line_feed {
                    joined.append(*pipe, b"\n");
                }
            }
            Line::Gap { .. } | Line::End(_) => return None,
        }
    }
    Some(joined)
}

fn whole(bytes: &[u8]) -> String {
    let mut text = String::new();
    for character in String::from_utf8_lossy(bytes).chars() {
        if character.is_control() && character != '\n' && character != '\t' {
            text.extend(character.escape_unicode());
        } else {
            text.push(character);
        }
    }
    text
}
