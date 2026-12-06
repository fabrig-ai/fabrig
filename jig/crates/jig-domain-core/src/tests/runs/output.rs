//! The output prefix and the process shape move in the same decision.
use crate::tests::*;
use crate::{OutputProof, OutputRecord, engine::Request};
use jig_domain_link::{
    self as wire, OutputBegin, OutputChunk, OutputEnd, OutputEnding, OutputGap, OutputPart, OutputPipe, OutputRun,
};

const TASK: u64 = 1;
const ATTEMPT: u64 = 2;
const PROCESS: u32 = 1;
const NEXT_PROCESS: u32 = 2;
const DATA: &[u8] = b"0123456789";
const LENGTH: u32 = 10; // DATA has one ten-byte run.
const OPEN: OutputProof = OutputProof { number: 1, process: PROCESS, length: 0, ended: false };
const WRITTEN: OutputProof = OutputProof { number: 2, length: 10, ..OPEN };
const ENDED: OutputProof = OutputProof { number: 3, ended: true, ..WRITTEN };

fn claim(output: Option<OutputProof>) -> Core {
    let mut core = new_core(config(40), &limits()).unwrap();
    let mut proof = RunProof::claimed(TASK, ATTEMPT, ATTEMPT, None, fleet::HostKind::Worker);
    proof.output = output;
    core.runs.seed_proof(TASK, proof);
    core
}

fn begin(number: u32, process: u32) -> wire::Output {
    wire::Output {
        number,
        process,
        at: 0,
        part: OutputPart::Begin(OutputBegin { label: b"build".as_slice().into(), started: Wall::EPOCH }),
    }
}

fn chunk(number: u32, at: u64, bytes: &[u8], run_lengths: &[u32]) -> wire::Output {
    let mut runs = List::with_capacity(u32::try_from(run_lengths.len()).unwrap());
    for &length in run_lengths {
        runs.push(OutputRun { pipe: OutputPipe::Stdout, length }).unwrap();
    }
    let runs = runs.into_boxed();
    wire::Output { number, process: PROCESS, at, part: OutputPart::Chunk(OutputChunk { bytes: bytes.into(), runs }) }
}

fn gap(number: u32, at: u64, bytes: u64) -> wire::Output {
    wire::Output { number, process: PROCESS, at, part: OutputPart::Gap(OutputGap { bytes }) }
}

fn end(number: u32, at: u64) -> wire::Output {
    let end = OutputEnd { ending: OutputEnding::Exited { code: 0 }, ended: Wall::EPOCH, read: at, dropped: 0 };
    wire::Output { number, process: PROCESS, at, part: OutputPart::End(end) }
}

fn proof_then_ack(core: &Core, mut out: Queue<Output>, expected: OutputProof) {
    let Some(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(saved)))))) = out.pop() else {
        panic!("the proof moves in the same decision: {out:?}");
    };
    assert_eq!(saved.output, Some(expected));
    assert_eq!(core.runs.proof(TASK), Some(&saved));
    only_held_ack(out, expected.number);
}

fn only_held_ack(mut out: Queue<Output>, number: u32) {
    let next = out.pop().expect("one acknowledgement");
    assert!(!next.is_now(), "settlement waits for durability");
    let Output::Host(HostWork::TaskOutputKept { task, attempt, output }) = next else {
        panic!("a kept record's acknowledgement: {next:?}");
    };
    assert_eq!((task, attempt, output), (TASK, ATTEMPT, number));
    assert!(out.is_empty(), "the acknowledgement is the last effect");
}

#[test]
fn following_output_appends_with_its_proof_before_acknowledgement() {
    const GAP_LENGTH: u64 = 4;
    let cases = [
        (None, begin(1, PROCESS), OPEN),
        (Some(OPEN), chunk(2, 0, DATA, &[LENGTH]), WRITTEN),
        (Some(WRITTEN), gap(3, WRITTEN.length, GAP_LENGTH), OutputProof { number: 3, length: 14, ..WRITTEN }),
        (Some(WRITTEN), end(3, WRITTEN.length), ENDED),
        (Some(ENDED), begin(4, NEXT_PROCESS), OutputProof { number: 4, process: NEXT_PROCESS, ..OPEN }),
    ];
    for (before, output, after) in cases {
        let mut core = claim(before);
        let mut out = core.keep_output(TASK, ATTEMPT, output.clone());
        let Some(Output::Port(Request::Write(Write::Output { task: TASK, record }))) = out.pop() else {
            panic!("following output appends: {output:?}");
        };
        assert_eq!(
            record,
            OutputRecord { attempt: ATTEMPT, process: output.process, at: output.at, part: output.part }
        );
        proof_then_ack(&core, out, after);
    }
}

#[test]
fn output_that_does_not_follow_only_advances_its_number() {
    let no_process = OutputProof { number: 1, process: 0, length: 0, ended: true };
    let full = OutputProof { length: u64::MAX, ..WRITTEN };
    let cases = [
        (None, begin(1, NEXT_PROCESS), no_process),
        (None, wire::Output { at: 1, ..begin(1, PROCESS) }, no_process),
        (Some(WRITTEN), chunk(3, 5, DATA, &[LENGTH]), OutputProof { number: 3, ..WRITTEN }),
        (Some(WRITTEN), begin(3, NEXT_PROCESS), OutputProof { number: 3, ..WRITTEN }),
        (Some(OPEN), chunk(2, 0, DATA, &[0, LENGTH]), OutputProof { number: 2, ..OPEN }),
        (Some(OPEN), chunk(2, 0, DATA, &[LENGTH + 1]), OutputProof { number: 2, ..OPEN }),
        (Some(OPEN), chunk(2, 0, b"", &[]), OutputProof { number: 2, ..OPEN }),
        (Some(OPEN), gap(2, 0, 0), OutputProof { number: 2, ..OPEN }),
        (Some(ENDED), gap(4, ENDED.length, 1), OutputProof { number: 4, ..ENDED }),
        (Some(full), gap(3, full.length, 1), OutputProof { number: 3, ..full }),
    ];
    for (before, output, after) in cases {
        let mut core = claim(before);
        let out = core.keep_output(TASK, ATTEMPT, output);
        proof_then_ack(&core, out, after);
    }
}

#[test]
fn copies_only_get_an_acknowledgement_held_until_durable() {
    let mut core = claim(Some(WRITTEN));
    only_held_ack(core.keep_output(TASK, ATTEMPT, chunk(WRITTEN.number, 0, DATA, &[LENGTH])), WRITTEN.number);
    assert_eq!(core.runs.proof(TASK).unwrap().output, Some(WRITTEN));
}

#[test]
fn output_with_a_missing_predecessor_is_busy_and_unwritten() {
    const EARLY: u32 = 3;
    let mut core = claim(Some(OPEN));
    let mut out = core.keep_output(TASK, ATTEMPT, chunk(EARLY, 0, DATA, &[LENGTH]));
    let next = out.pop().expect("one busy notice");
    assert!(next.is_now());
    let Output::Host(HostWork::OutputBusy { task, attempt, output }) = next else {
        panic!("the early record retries: {next:?}");
    };
    assert_eq!((task, attempt, output), (TASK, ATTEMPT, EARLY));
    assert!(out.is_empty());
    assert_eq!(core.runs.proof(TASK).unwrap().output, Some(OPEN));
}

#[test]
fn a_written_record_marks_only_its_task_subject() {
    use crate::documents::{QueryOrder, Subject, TaskQuery};
    use crate::reads::watches::WatchBinding;
    use crate::routing::flight::Flight;

    let (mut core, _) = make_tree();
    assert!(core.tasks.task(TASK).is_some());
    core.runs.seed_proof(TASK, RunProof::claimed(TASK, ATTEMPT, ATTEMPT, None, fleet::HostKind::Worker));
    let mut tasks = List::with_capacity(1);
    tasks.push(TASK).unwrap();
    let subjects = [
        Subject::Task { task: TASK },
        Subject::Task { task: TASK + 1 },
        Subject::Tree { task: TASK },
        Subject::Chips { tasks: tasks.clone() },
        Subject::Query {
            query: TaskQuery {
                parts: List::with_capacity(0),
                project: Some(1),
                requester: None,
                root: None,
                parent: None,
                label: None,
                phase: None,
                executor: None,
                tracked: None,
                work_roots: false,
                order: QueryOrder::Number,
            },
        },
        Subject::Inbox { party: 1, project: Some(1), parts: List::with_capacity(0) },
        Subject::Summary { project: 1 },
    ];
    let names = subjects.map(|subject| {
        let name = core.watches.bind_subject(subject).unwrap();
        let _watch = core.flights.fly(Flight::Watch {
            watcher: name.token(),
            binding: WatchBinding {
                party: 1,
                sign_in: 10,
                subject: name,
                window: window(),
                inbox_tasks: tasks.clone(),
                inbox_needs: List::with_capacity(0),
                goal_inputs: Map::uncapped(),
                work_origins: Map::uncapped(),
                parts: crate::reads::parts::retry::Wait::None,
            },
        });
        name
    });
    let first = begin(1, PROCESS);
    let _written = core.keep_output(TASK, ATTEMPT, first.clone());
    assert_eq!(core.watches.subject_marks().len(), 1);
    assert!(core.watches.subject_marks().contains(&names[0]));
    assert!(core.watches.take_summary_touches().is_empty());
    core.watches.unmark_subject(names[0]);
    let _copy = core.keep_output(TASK, ATTEMPT, first);
    let _not_following = core.keep_output(TASK, ATTEMPT, begin(2, NEXT_PROCESS));
    assert!(!core.watches.marks_owed());
}
