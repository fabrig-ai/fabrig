//! Job output at the hub boundary (jig/docs/design/protocol/channel/output.md, 3–4).

use super::{Harness, jobs};
use crate::{Event, FromJob, JobEnding, LinkDown, LinkUp, Request, ToJob};
use jig_domain_link::{
    Hosting, Output, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputPart, OutputPipe, OutputRun, Phase,
};
use skein_lib::{List, Token, Wall, bytes::zeroed};

const PROCESS: u32 = 1;
const LABEL_BOUND: usize = 256;
const CHUNK_BOUND: usize = 1_048_576;
const RUN_BOUND: usize = 65_536;
const LARGE_CHUNK: usize = 5_000; // Larger than the 1,000-byte room.

fn begin(label_bytes: usize) -> OutputPart {
    let mut label = zeroed(label_bytes);
    label.fill(b'x');
    OutputPart::Begin(OutputBegin { label, started: Wall::EPOCH })
}

fn chunk(bytes: usize, runs: usize) -> OutputPart {
    let run = OutputRun {
        pipe: OutputPipe::Stdout,
        length: u32::try_from(bytes.checked_div(runs).expect("nonempty runs")).expect("chunk run length"),
    };
    let mut parts = List::with_capacity(u32::try_from(runs).expect("test run count"));
    for _ in 0..runs {
        parts.push(run).expect("capacity for each run");
    }
    OutputPart::Chunk(OutputChunk { bytes: zeroed(bytes), runs: parts.into_boxed() })
}

fn end(read: u64) -> OutputPart {
    OutputPart::End(OutputEnd { ending: OutputEnding::Exited { code: 0 }, ended: Wall::EPOCH, read, dropped: 0 })
}

fn tell(h: &mut Harness, owner: Token, at: u64, part: OutputPart) -> Box<[Request]> {
    h.step(Event::Job(FromJob::Output { owner, process: PROCESS, at, part }))
}

fn kept(h: &mut Harness, number: u32) -> Box<[Request]> {
    h.step(Event::Down(LinkDown::OutputKept { run: jobs::RUN, attempt: jobs::ATTEMPT, output: number }))
}

fn record(number: u32, at: u64, part: OutputPart) -> Output {
    Output { number, process: PROCESS, at, part }
}

fn up(output: Output) -> LinkUp {
    LinkUp::Output { run: jobs::RUN, attempt: jobs::ATTEMPT, output }
}

fn took(owner: Token, output: Output) -> [Request; 2] {
    [Request::Up(up(output)), Request::Job(ToJob::OutputTaken { owner })]
}

fn running() -> (Harness, Token) {
    let mut h = jobs::harness();
    let owner = jobs::active(&mut h);
    (h, owner)
}

fn finish_and_go(h: &mut Harness, owner: Token) -> Box<[Request]> {
    h.step(jobs::finished(owner, None));
    h.step(jobs::gone(owner))
}

fn finished_answer() -> Request {
    jobs::answer(JobEnding::Finished { result: Box::from(&b"r"[..]), work: jobs::work() })
}

#[test]
fn output_is_taken_from_preparation_until_gone() {
    const LABEL_BYTES: usize = 4;
    let mut h = jobs::harness();
    let owner = jobs::assign(&mut h);
    let part = begin(LABEL_BYTES);
    assert_eq!(&*tell(&mut h, owner, 0, part.clone()), took(owner, record(1, 0, part.clone())));
    assert!(kept(&mut h, 1).is_empty());

    h.step(Event::Prepared { owner, workspace: jobs::SPACE });
    // The capability need not have replied Started yet.
    let unknown = Token::new(7000);
    assert_eq!(tell(&mut h, unknown, 0, part.clone()).as_ref(), []);
    assert_eq!(&*tell(&mut h, owner, 0, end(0)), took(owner, record(2, 0, end(0))));
    h.step(jobs::gone(owner));
    assert_eq!(tell(&mut h, owner, 0, part.clone()).as_ref(), []);

    let mut h = jobs::harness();
    let owner = jobs::assign(&mut h);
    assert_eq!(
        &*h.step(Event::Down(LinkDown::Cancel { run: jobs::RUN, attempt: jobs::ATTEMPT })),
        [Request::Abort { owner }],
    );
    assert_eq!(&*tell(&mut h, owner, 0, part.clone()), took(owner, record(1, 0, part)));
    let large = chunk(LARGE_CHUNK, 1);
    assert!(tell(&mut h, owner, 0, large.clone()).is_empty());
    assert_eq!(&*kept(&mut h, 1), took(owner, record(2, 0, large)));
}

#[test]
fn output_past_wire_bounds_returns_credit_without_a_number() {
    for (past, at_bound) in [
        (begin(LABEL_BOUND + 1), begin(LABEL_BOUND)),
        (chunk(CHUNK_BOUND + 1, 1), chunk(CHUNK_BOUND, 1)),
        (chunk(RUN_BOUND + 1, RUN_BOUND + 1), chunk(RUN_BOUND, RUN_BOUND)),
    ] {
        let (mut h, owner) = running();
        assert_eq!(&*tell(&mut h, owner, 0, past), [Request::Job(ToJob::OutputTaken { owner })]);
        assert_eq!(&*tell(&mut h, owner, 0, at_bound.clone()), took(owner, record(1, 0, at_bound)));
    }
}

#[test]
fn a_waiting_chunk_gets_its_number_when_room_frees() {
    // Room is 1,000: 975 used, then a 175-byte record waits.
    const FIRST: usize = 900;
    const SECOND: usize = 100;
    const NEXT_AT: u64 = 900;
    let (mut h, owner) = running();
    let first = chunk(FIRST, 1);
    assert_eq!(&*tell(&mut h, owner, 0, first.clone()), took(owner, record(1, 0, first)));

    // Overrides take effect at hub start, not mid-attempt.
    h.env.limits.output_room_bytes = 2_000;
    let second = chunk(SECOND, 1);
    assert_eq!(tell(&mut h, owner, NEXT_AT, second.clone()).as_ref(), []);
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 2), None);

    let other_attempt = Token::new(71);
    assert_eq!(
        h.step(Event::Down(LinkDown::OutputKept { run: jobs::RUN, attempt: other_attempt, output: 1 })).as_ref(),
        []
    );
    let second = record(2, NEXT_AT, second);
    assert_eq!(&*kept(&mut h, 1), took(owner, second.clone()));
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 1), None);
    assert_eq!(h.domain.output(jobs::RUN, other_attempt, 2), None);
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 2), Some(second));
}

#[test]
fn a_record_can_fill_the_room_exactly() {
    // Two 67-byte charges, two runs and 850 body bytes fill the 1,000-byte room.
    const FIRST: usize = 800;
    const SECOND: usize = 50;
    const NEXT_AT: u64 = 800;
    let (mut h, owner) = running();
    tell(&mut h, owner, 0, chunk(FIRST, 1));
    let part = chunk(SECOND, 1);
    assert_eq!(&*tell(&mut h, owner, NEXT_AT, part.clone()), took(owner, record(2, NEXT_AT, part)));
}

#[test]
fn every_run_in_a_chunk_counts_toward_the_room() {
    const BYTES: usize = 100;
    const RUNS: usize = 20;
    // The second chunk costs 327; the first leaves 327 bytes or one less.
    for (first, fits) in [(598_usize, true), (599_usize, false)] {
        let (mut h, owner) = running();
        tell(&mut h, owner, 0, chunk(first, 1));
        let at = u64::try_from(first).expect("first chunk's offset");
        let part = chunk(BYTES, RUNS);
        let requests = tell(&mut h, owner, at, part.clone());
        let expected = took(owner, record(2, at, part));
        if fits {
            assert_eq!(requests.as_ref(), expected);
        } else {
            assert_eq!(requests.as_ref(), []);
            assert_eq!(&*kept(&mut h, 1), expected);
        }
    }
}

#[test]
fn a_chunk_larger_than_the_room_can_go_alone() {
    let (mut h, owner) = running();
    let part = chunk(LARGE_CHUNK, 1);
    assert_eq!(&*tell(&mut h, owner, 0, part.clone()), took(owner, record(1, 0, part)));
}

#[test]
fn gone_does_not_send_a_second_over_room_record() {
    let (mut h, owner) = running();
    let part = chunk(LARGE_CHUNK, 1);
    tell(&mut h, owner, 0, part.clone());
    let at = u64::try_from(LARGE_CHUNK).expect("first chunk's offset");
    assert_eq!(tell(&mut h, owner, at, part.clone()).as_ref(), []);

    assert_eq!(&*finish_and_go(&mut h, owner), [Request::Release { workspace: jobs::SPACE }]);
    assert_eq!(&*kept(&mut h, 1), took(owner, record(2, at, part)));
    assert_eq!(&*kept(&mut h, 2), [finished_answer()]);
}

#[test]
fn a_gone_jobs_waiting_chunk_takes_the_freed_room() {
    // The begin costs 175. The chunks cost 575 and 425: they fit together only after the begin is kept.
    const LABEL_BYTES: usize = 108;
    const FIRST: usize = 500;
    const SECOND: usize = 350;
    let (mut h, owner) = running();
    tell(&mut h, owner, 0, begin(LABEL_BYTES));
    tell(&mut h, owner, 0, chunk(FIRST, 1));
    let at = u64::try_from(FIRST).expect("first chunk's offset");
    let part = chunk(SECOND, 1);
    assert_eq!(tell(&mut h, owner, at, part.clone()).as_ref(), []);

    assert_eq!(&*finish_and_go(&mut h, owner), [Request::Release { workspace: jobs::SPACE }]);
    assert_eq!(&*kept(&mut h, 1), took(owner, record(3, at, part)));
    assert_eq!(h.domain.retained_outputs(), 2);
    assert_eq!(kept(&mut h, 2).as_ref(), []);
    assert_eq!(&*kept(&mut h, 3), [finished_answer()]);
}

#[test]
fn gone_leaves_the_end_waiting_until_a_cumulative_receipt() {
    // Label 16 + chunks 600 and 101 + two runs of 8 + four charges of 67 is 1,001: the end waits.
    const LABEL_BYTES: usize = 16;
    const FIRST: usize = 600;
    const SECOND: usize = 101;
    const END_AT: u64 = 701;
    let (mut h, owner) = running();
    tell(&mut h, owner, 0, begin(LABEL_BYTES));
    tell(&mut h, owner, 0, chunk(FIRST, 1));
    let at = u64::try_from(FIRST).expect("first chunk's offset");
    let second = chunk(SECOND, 1);
    tell(&mut h, owner, at, second.clone());
    let end = end(END_AT);
    assert_eq!(tell(&mut h, owner, END_AT, end.clone()).as_ref(), []);
    assert_eq!(&*finish_and_go(&mut h, owner), [Request::Release { workspace: jobs::SPACE }]);
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 4), None);

    // One cumulative receipt clears the begin and first chunk, not the second.
    let end = record(4, END_AT, end);
    assert_eq!(&*kept(&mut h, 2), took(owner, end.clone()));
    assert_eq!(h.domain.kept_answers(), 0);
    assert_eq!(h.domain.retained_outputs(), 2);
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 1), None);
    assert_eq!(h.domain.output(jobs::RUN, jobs::ATTEMPT, 2), None);
    assert_eq!(h.domain.output_at(0), Some(up(record(3, at, second))));
    assert_eq!(h.domain.output_at(1), Some(up(end)));

    h.step(Event::LinkLost);
    let requests = h.step(jobs::opened());
    let [Request::Hello { hello }] = requests.as_ref() else { panic!("expected rehello: {requests:?}") };
    assert_eq!(hello.hosting.as_ref(), [Hosting { run: jobs::RUN, attempt: jobs::ATTEMPT, phase: Phase::Ending }]);
    assert_eq!(&*kept(&mut h, 4), [finished_answer()]);
    assert_eq!(h.domain.retained_outputs(), 0);
    assert_eq!(h.domain.kept_answers(), 1);
    assert_eq!(kept(&mut h, 4).as_ref(), []);
}
