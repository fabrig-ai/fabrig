//! The worker's records with a real hub and a scripted process neighbour.
use jig_domain_link::{
    OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};
use skein_lib::Wall;
use temper_worker_domain::host;
use temper_worker_domain_world::whole::{close, jobs::Report, merge};

const CLOSE: &[u8] = b"hook `.temper/hooks/close`";
const PRE_MERGE: &[u8] = b"hook `.temper/hooks/pre-merge`";
const MERGE: &[u8] = b"hook `.temper/hooks/merge`";
const FIRST: u32 = 1;
const SECOND: u32 = 2;

fn parts(report: &Report) -> Vec<(u32, u64, OutputPart)> {
    report
        .output
        .iter()
        .enumerate()
        .map(|(index, record)| {
            assert_eq!(usize::try_from(record.number).expect("record ordinal"), index + 1);
            (record.process, record.at, record.part.clone())
        })
        .collect()
}

fn begin(label: &[u8]) -> OutputPart {
    OutputPart::Begin(OutputBegin { label: label.into(), started: Wall::EPOCH })
}

fn chunk(bytes: &[u8], runs: &[(OutputPipe, u32)]) -> OutputPart {
    let runs = runs.iter().map(|&(pipe, length)| OutputRun { pipe, length }).collect();
    OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs })
}

fn exited(code: u8, read: u64, dropped: u64) -> OutputPart {
    OutputPart::End(OutputEnd { ending: OutputEnding::Exited { code }, ended: Wall::EPOCH, read, dropped })
}

#[test]
fn a_close_hook_tells_both_pipes_in_read_order() {
    use OutputPipe::{Stderr, Stdout};
    let report = close::output(7, close::OutputCase::Interleaved).expect("close world settles");
    assert_eq!(
        parts(&report),
        [
            (FIRST, 0, begin(CLOSE)),
            (FIRST, 0, chunk(b"onetwothreefour", &[(Stdout, 3), (Stderr, 8), (Stdout, 4)])),
            (FIRST, 15, exited(0, 15, 0)),
        ]
    );
}

fn stalled_records() -> [(u32, u64, OutputPart); 5] {
    use OutputPipe::{Stderr, Stdout};
    [
        (FIRST, 0, begin(CLOSE)),
        (FIRST, 0, chunk(b"abcd", &[(Stdout, 4)])),
        (FIRST, 4, chunk(b"EFGH", &[(Stderr, 4)])),
        (FIRST, 8, OutputPart::Gap(OutputGap { bytes: 9 })),
        (FIRST, 17, chunk(b"rst", &[(Stdout, 3)])),
    ]
}

#[test]
fn a_stalled_hub_holds_gone_but_not_the_pipes() {
    let report = close::output(8, close::OutputCase::Stalled).expect("close world settles");
    let mut expected = stalled_records().to_vec();
    expected.push((FIRST, 20, exited(0, 20, 9)));
    assert_eq!(parts(&report), expected);
}

#[test]
fn a_close_chunk_flushes_at_its_first_bytes_deadline() {
    let report = close::output(9, close::OutputCase::Flush).expect("close world settles");
    assert_eq!(
        parts(&report),
        [(FIRST, 0, begin(CLOSE)), (FIRST, 0, chunk(b"ab", &[(OutputPipe::Stdout, 2)])), (FIRST, 2, exited(0, 2, 0)),]
    );
}

#[test]
fn a_failed_wait_tells_its_remaining_bytes_but_no_end() {
    let report = close::output(10, close::OutputCase::WaitFailed).expect("close world settles");
    assert_eq!(parts(&report), stalled_records());
    let Some(host::JobEnding::Failed { failure, detail, .. }) = &report.answer else { panic!("the wait failed") };
    assert_eq!(*failure, host::JobFailure::Failed);
    assert_eq!(detail.as_ref(), b"signal: wait failed: Other");
}

fn preparatory_records(code: u8, stderr: &[u8]) -> [(u32, u64, OutputPart); 3] {
    let read = u32::try_from(stderr.len()).expect("fixed stderr");
    [
        (FIRST, 0, begin(PRE_MERGE)),
        (FIRST, 0, chunk(stderr, &[(OutputPipe::Stderr, read)])),
        (FIRST, u64::from(read), exited(code, u64::from(read), 0)),
    ]
}

#[test]
fn preparation_waits_for_pre_merge_output_before_starting_merge() {
    let report = merge::output(11, merge::PreparationOutput::Ready).expect("merge world settles");
    let mut expected = preparatory_records(0, b"prep").to_vec();
    expected.extend([(SECOND, 0, begin(MERGE)), (SECOND, 0, exited(0, 0, 0))]);
    assert_eq!(parts(&report), expected);
}

#[test]
fn a_failed_preparation_tells_its_hook_before_answering() {
    let report = merge::output(12, merge::PreparationOutput::Failed).expect("merge world settles");
    assert_eq!(parts(&report), preparatory_records(2, b"pre-merge failed"));
    let Some(host::JobEnding::Failed { failure, detail, .. }) = &report.answer else { panic!("preparation failed") };
    assert_eq!(*failure, host::JobFailure::Unprepared(host::Preparation::Transient));
    assert_eq!(detail.as_ref(), b"plain merge failed");
}

#[test]
fn a_cancel_during_the_preparation_output_wait_keeps_the_output() {
    let report = merge::output(13, merge::PreparationOutput::Cancelled).expect("merge world settles");
    assert_eq!(parts(&report), preparatory_records(0, b"prep"));
    let Some(host::JobEnding::Failed { failure, .. }) = &report.answer else { panic!("the job was cancelled") };
    assert_eq!(*failure, host::JobFailure::Cancelled(host::Reason::Engine));
}
