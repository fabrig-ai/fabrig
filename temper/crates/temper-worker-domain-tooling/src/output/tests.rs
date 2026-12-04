use jig_domain_link::{
    OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use skein_lib::bytes::copy_of;
use skein_lib::{Duration, List, Time, Wall};

use crate::{JobOutput, OutputBounds};
use OutputPipe::{Stderr, Stdout};

const LABEL: &[u8] = b"hook `.temper/hooks/close`";
const W: Wall = Wall::from_nanos(1_000_000);
const W2: Wall = Wall::from_nanos(2_000_000);
const T: Time = Time::from_nanos(1_234);
const EXITED: OutputEnding = OutputEnding::Exited { code: 0 };
const FLUSH: Duration = Duration::from_secs(1);
const BOUNDS: OutputBounds =
    OutputBounds { head_bytes: 1_048_576, tail_bytes: 1_024, chunk_bytes: 65_536, flush: FLUSH };
const FOUR: OutputBounds = OutputBounds { head_bytes: 8, tail_bytes: 4, chunk_bytes: 4, ..BOUNDS };

type Record = (u32, u64, OutputPart);

fn started(bounds: OutputBounds) -> JobOutput {
    let mut output = JobOutput::new(bounds);
    output.begin(LABEL, W);
    take(&mut output, T);
    output
}

fn take(output: &mut JobOutput, now: Time) -> Record {
    let record = output.tell(now).expect("a record is due");
    output.taken();
    record
}

fn drain(output: &mut JobOutput) -> List<Record> {
    let mut records = List::uncapped();
    while let Some(record) = output.tell(T) {
        records.push(record).expect("room for every record");
        output.taken();
    }
    records
}

fn begin(process: u32, label: &[u8]) -> Record {
    (process, 0, OutputPart::Begin(OutputBegin { label: copy_of(label), started: W }))
}

fn chunk(process: u32, at: u64, bytes: &[u8], runs: &[(OutputPipe, u32)]) -> Record {
    let mut list = List::uncapped();
    for &(pipe, length) in runs {
        list.push(OutputRun { pipe, length }).expect("room for the expected runs");
    }
    let chunk = OutputChunk { bytes: copy_of(bytes), runs: list.into_boxed() };
    (process, at, OutputPart::Chunk(chunk))
}

fn gap(process: u32, at: u64, bytes: u64) -> Record {
    (process, at, OutputPart::Gap(OutputGap { bytes }))
}

fn end(process: u32, read: u64, dropped: u64) -> Record {
    (process, read, OutputPart::End(OutputEnd { ending: EXITED, ended: W2, read, dropped }))
}

#[test]
fn interleaved_reads_keep_their_order_and_merge_matching_runs() {
    let mut output = JobOutput::new(BOUNDS);
    assert_eq!(output.begin(LABEL, W), 1);
    assert_eq!(take(&mut output, T), begin(1, LABEL));
    for (pipe, bytes) in [(Stdout, b"ab".as_slice()), (Stderr, b"cd"), (Stdout, b"e"), (Stdout, b"f")] {
        output.read(pipe, bytes, T);
    }
    assert_eq!(output.tell(T), None);
    output.end(EXITED, W2);
    assert_eq!(
        drain(&mut output).as_slice(),
        [chunk(1, 0, b"abcdef", &[(Stdout, 2), (Stderr, 2), (Stdout, 2)]), end(1, 6, 0)]
    );
    assert!(output.told_all());
}

#[test]
fn a_read_splits_at_both_chunk_and_head_bounds() {
    let mut output = started(FOUR);
    output.read(Stdout, b"abcdefghijklmnop", T);
    assert_eq!(
        drain(&mut output).as_slice(),
        [chunk(1, 0, b"abcd", &[(Stdout, 4)]), chunk(1, 4, b"efgh", &[(Stdout, 4)])]
    );
    output.end(EXITED, W2);
    assert_eq!(drain(&mut output).as_slice(), [gap(1, 8, 4), chunk(1, 12, b"mnop", &[(Stdout, 4)]), end(1, 16, 4)]);
}

#[test]
fn the_tail_starts_inside_a_run_and_keeps_pipe_changes() {
    let mut output = started(OutputBounds { head_bytes: 1, ..FOUR });
    output.read(Stdout, b"ab", T);
    take(&mut output, T);
    output.read(Stderr, b"cdef", T);
    output.read(Stdout, b"gh", T);
    output.end(EXITED, W2);
    assert_eq!(
        drain(&mut output).as_slice(),
        [gap(1, 1, 3), chunk(1, 4, b"efgh", &[(Stderr, 2), (Stdout, 2)]), end(1, 8, 3)]
    );
}

#[test]
fn flush_is_due_one_interval_after_the_first_byte() {
    let mut output = started(BOUNDS);
    let deadline = T.saturating_add(FLUSH);
    let just_before = T.saturating_add(Duration::from_nanos(999_999_999));
    output.read(Stdout, b"ab", T);
    output.read(Stdout, b"c", just_before);
    assert_eq!(output.deadline(), Some(deadline));
    assert_eq!(output.tell(just_before), None);
    assert_eq!(take(&mut output, deadline), chunk(1, 0, b"abc", &[(Stdout, 3)]));
}

#[test]
fn a_stall_drops_bytes_after_one_chunk_then_recovers() {
    let mut output = JobOutput::new(OutputBounds { head_bytes: 1_024, ..FOUR });
    output.begin(LABEL, W);
    output.tell(T).expect("begin waits to be taken");
    for bytes in [b"abcd".as_slice(), b"efgh", b"ij"] {
        output.read(Stdout, bytes, T);
    }
    assert_eq!(output.tell(T), None);
    output.taken();
    assert_eq!(output.tell(T), Some(chunk(1, 0, b"abcd", &[(Stdout, 4)])));
    output.read(Stdout, b"kl", T);
    output.taken();
    assert_eq!(take(&mut output, T), gap(1, 4, 6));
    output.end(EXITED, W2);
    assert_eq!(drain(&mut output).as_slice(), [chunk(1, 10, b"kl", &[(Stdout, 2)]), end(1, 12, 6)]);
}

#[test]
fn alternating_pipes_fill_a_chunk_at_the_runs_ceiling() {
    const RUNS: usize = 65_536; // The wire's runs ceiling (jig/docs/design/protocol/channel/output.md, 2).
    let mut output = started(OutputBounds { chunk_bytes: 131_072, ..BOUNDS });
    for i in 0..=RUNS {
        let pipe = if i % 2 == 0 { Stdout } else { Stderr };
        output.read(pipe, b"x", T);
    }
    let (process, at, part) = take(&mut output, T);
    let OutputPart::Chunk(chunk) = part else { unreachable!("expected a chunk, got {part:?}") };
    assert_eq!((process, at, chunk.bytes.len(), chunk.runs.len()), (1, 0, RUNS, RUNS));
}

#[test]
fn the_second_process_starts_at_zero_after_the_first_end() {
    const OTHER: &[u8] = b"hook `.temper/hooks/finish`";
    let mut output = started(FOUR);
    output.read(Stdout, b"abc", T);
    output.end(EXITED, W2);
    assert_eq!(output.begin(OTHER, W), 2);
    output.read(Stderr, b"de", T);
    output.end(EXITED, W2);
    assert_eq!(
        drain(&mut output).as_slice(),
        [
            chunk(1, 0, b"abc", &[(Stdout, 3)]),
            end(1, 3, 0),
            begin(2, OTHER),
            chunk(2, 0, b"de", &[(Stderr, 2)]),
            end(2, 2, 0),
        ]
    );
}

#[test]
fn three_backlogged_processes_each_keep_one_chunk_and_their_tail() {
    let mut output = JobOutput::new(OutputBounds { head_bytes: 5, tail_bytes: 3, chunk_bytes: 2, ..BOUNDS });
    output.begin(b"pre-merge", W);
    output.tell(T).expect("first begin is in flight");
    output.read(Stdout, b"abcdefghi", T);
    output.end(EXITED, W2);
    for (label, pipe, bytes) in [(b"merge".as_slice(), Stderr, b"jklmnopqr"), (b"close", Stdout, b"stuvwxyz!")] {
        output.begin(label, W);
        output.read(pipe, bytes, T);
        output.end(EXITED, W2);
    }
    output.taken();
    assert_eq!(
        drain(&mut output).as_slice(),
        [
            chunk(1, 0, b"ab", &[(Stdout, 2)]),
            gap(1, 2, 4),
            chunk(1, 6, b"gh", &[(Stdout, 2)]),
            chunk(1, 8, b"i", &[(Stdout, 1)]),
            end(1, 9, 4),
            begin(2, b"merge"),
            chunk(2, 0, b"jk", &[(Stderr, 2)]),
            gap(2, 2, 4),
            chunk(2, 6, b"pq", &[(Stderr, 2)]),
            chunk(2, 8, b"r", &[(Stderr, 1)]),
            end(2, 9, 4),
            begin(3, b"close"),
            chunk(3, 0, b"st", &[(Stdout, 2)]),
            gap(3, 2, 4),
            chunk(3, 6, b"yz", &[(Stdout, 2)]),
            chunk(3, 8, b"!", &[(Stdout, 1)]),
            end(3, 9, 4),
        ]
    );
}

#[test]
fn a_zero_head_keeps_only_the_tail() {
    let mut output = started(OutputBounds { head_bytes: 0, ..FOUR });
    output.read(Stderr, b"abcdef", T);
    assert_eq!(output.tell(T), None);
    output.end(EXITED, W2);
    assert_eq!(drain(&mut output).as_slice(), [gap(1, 0, 2), chunk(1, 2, b"cdef", &[(Stderr, 4)]), end(1, 6, 2)]);
}

#[test]
fn a_zero_tail_keeps_all_post_head_bytes_in_one_gap() {
    let mut output = started(OutputBounds { tail_bytes: 0, ..FOUR });
    output.read(Stdout, b"abcdefghijk", T);
    drain(&mut output);
    output.read(Stderr, b"lmno", T);
    output.end(EXITED, W2);
    assert_eq!(drain(&mut output).as_slice(), [gap(1, 8, 7), end(1, 15, 7)]);
}

#[test]
fn labels_stop_at_the_last_character_within_the_bound() {
    const LABEL_BYTES: usize = 256; // The wire's label ceiling (jig/docs/design/protocol/channel/output.md, 2).
    const LONG_LABEL_BYTES: usize = 300;
    const BEFORE_MULTIBYTE: usize = 255;
    let ascii = [b'a'; LONG_LABEL_BYTES];
    let mut multibyte = ascii;
    let across_cut = multibyte.get_mut(BEFORE_MULTIBYTE..257).expect("space for a character across the cut");
    for (byte, value) in across_cut.iter_mut().zip("é".bytes()) {
        *byte = value;
    }
    for (label, expected) in [(ascii, &[b'a'; LABEL_BYTES][..]), (multibyte, &[b'a'; BEFORE_MULTIBYTE][..])] {
        let mut output = JobOutput::new(BOUNDS);
        output.begin(&label, W);
        assert_eq!(take(&mut output, T), begin(1, expected));
    }
}

#[test]
fn a_missing_exit_suppresses_later_process_records() {
    let mut output = started(FOUR);
    output.read(Stderr, b"last", T);
    output.end_unobserved();
    output.begin(b"later process", W2);
    output.read(Stdout, b"not reported", T);
    output.end(EXITED, W2);
    assert_eq!(output.tell(T), Some(chunk(1, 0, b"last", &[(Stderr, 4)])));
    assert!(output.told_all(), "the last chunk need not be taken to settle");
    output.taken();
    assert_eq!(output.tell(T), None);
}
