//! Actions reads and writes through the neutral step.

use skein_forge::api::{
    Answer, Check, Conclusion, Error, Event, Input, JobAttempt, JobState, LogPart, Op, Read, RunJob, RunState, Status,
    Step, Write,
};
use skein_lib::bytes::copy_of;
use skein_lib::{Duration, Time};

use super::actions::dispatch_setup;
use super::neutral::{ADDRESS, FACE};
use super::{ENGINE, FIRST, Harness, MAIN, PERSON, REPOSITORY, calm, names};
use crate::api as raw;
use crate::neutral::Face;
use crate::{Config, commit_bytes, lay};

const GATE: &[u8] = b"gate.yml";
const CI: &[u8] = b"ci";
// One workflow with one job in a fresh store.
const RUN: u64 = 1;
const JOB: u64 = 1;

fn attempt() -> JobAttempt {
    JobAttempt { head: commit_bytes(FIRST), run: RUN, job: JOB, attempt: 1 }
}

fn dispatch(branch: &[u8], inputs: Box<[Input]>) -> Op {
    Op::Write(Write::Dispatch { workflow: copy_of(GATE), branch: copy_of(branch), inputs })
}

fn dispatched(config: Config) -> Harness {
    let mut h = Harness::with(config, dispatch_setup(&[CI]));
    h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(MAIN, Box::new([]))).unwrap();
    h
}

fn runs(workflow: &[u8], commit: u64, page: u32) -> Op {
    Op::Read(Read::Runs { workflow: copy_of(workflow), commit: commit_bytes(commit), page })
}

#[test]
fn neutral_dispatch_keeps_inputs_at_the_selected_branch_head() {
    let mut h = Harness::with(calm(), dispatch_setup(&[CI]));
    let branch = b"topic";
    let head = h.commit(FIRST, &[(b"note", b"branch contents")]);
    h.push(ENGINE, branch, head).unwrap();
    let input = Input { name: copy_of(b"sample"), value: copy_of(b"full value") };
    let result = h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(branch, Box::new([input.clone()])));
    let Ok(raw::Answer::Run(run)) = h.inspect(&raw::Read::Run { run: RUN }) else { panic!("the dispatched run") };
    assert_eq!(result, Ok(Answer::Done));
    assert_eq!(run.commit, head);
    assert_eq!(run.inputs.as_ref(), &[(input.name, input.value)]);
}

#[test]
fn neutral_run_pages_follow_face_rows_and_filters() {
    // Four dispatched runs with a three-row face and a two-row raw page.
    const RUNS: u64 = 4;
    let mut h = dispatched(calm());
    for _ in RUN..RUNS {
        h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(MAIN, Box::new([]))).unwrap();
    }
    let other = h.commit(FIRST, &[(b"note", b"another head")]);
    h.settle();
    let none: &[u64] = &[];
    for (op, numbers, more) in [
        (runs(GATE, FIRST, 1), [4, 3, 2].as_slice(), true),
        (runs(GATE, FIRST, 2), [1].as_slice(), false),
        (runs(GATE, FIRST, 3), none, false),
        (runs(b"absent.yml", FIRST, 1), none, false),
        (runs(GATE, other, 1), none, false),
    ] {
        let answer = h.call_neutral(&FACE, ADDRESS, PERSON, op).unwrap();
        let Answer::Runs { runs, more: continuation } = answer else { panic!("a run page") };
        assert_eq!(runs.len(), numbers.len());
        assert_eq!(continuation, more);
        for (run, number) in runs.iter().zip(numbers) {
            assert_eq!(run.number, *number);
            assert_eq!(run.workflow.as_ref(), GATE);
            assert_eq!(run.commit, commit_bytes(FIRST));
            assert_eq!(run.event, Event::Dispatch);
            assert_eq!(run.actor, ENGINE);
            assert!(run.jobs.is_empty(), "listing does not read jobs");
        }
    }
}

#[test]
fn neutral_single_run_attaches_failed_job_in_one_call() {
    let mut configured = dispatch_setup(&[CI]);
    configured.name = copy_of(b"other/project");
    let config = Config { setup_faults: 1000, rate_limit: 2, ..calm() };
    let mut h = Harness::with(config, configured);
    h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(MAIN, Box::new([]))).unwrap();
    h.settle();
    let before = h.domain.tally().answered;
    let answer = h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Run { run: RUN })).unwrap();
    let Answer::Run(run) = answer else { panic!("one run") };
    assert_eq!(run.url.as_ref(), b"http://forge/other/project/actions/runs/1");
    assert_eq!((run.state, run.conclusion), (RunState::Completed, Some(Conclusion::Failure)));
    assert_eq!(
        run.jobs.as_ref(),
        &[RunJob {
            id: attempt().job,
            name: copy_of(CI),
            attempt: 1,
            state: RunState::Completed,
            conclusion: Some(Conclusion::Failure),
            steps: 3, // Setup, workflow, and completion.
            step: Some(Step { number: 0, name: copy_of(b"Set up job") }),
        }],
    );
    assert_eq!(h.domain.tally().answered, before + 1);
    // One of this reader's two calls is still available in the window.
    assert_eq!(
        h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Checks { commit: run.commit })),
        Ok(Answer::Checks(Box::new([])))
    );
}

#[test]
fn neutral_checks_pin_the_attempt_for_the_running_step() {
    let mut h = Harness::new(calm());
    let head = lay::Head {
        commit: FIRST,
        by: ENGINE,
        ago: Duration::ZERO,
        jobs: Box::new([lay::Job::Running { left: Duration::from_secs(30) }]),
    };
    lay::checks(&mut h.domain, &h.env, REPOSITORY, head).unwrap();
    let answer =
        h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Checks { commit: commit_bytes(FIRST) })).unwrap();
    let Answer::Checks(checks) = answer else { panic!("the check contexts") };
    assert_eq!(
        checks.as_ref(),
        &[Status {
            at: Time::ZERO,
            context: copy_of(CI),
            check: Check::Pending,
            description: copy_of(b"CI pending"),
            url: copy_of(b"/ai/kit/actions/runs/1/jobs/0"),
            job: Some(attempt()),
        }]
    );
    let pinned = checks.first().unwrap().job.unwrap();
    assert_eq!(
        h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::JobState { attempt: pinned })),
        Ok(Answer::JobState {
            attempt: pinned,
            state: JobState::Running,
            labels: Box::new([]),
            step: Some(Step { number: 1, name: copy_of(b"Run ci") }),
            cut: false,
        }),
    );
}

#[test]
fn neutral_job_state_distinguishes_runner_and_dependency_waits() {
    let check = b"check";
    let label = b"linux";
    let mut configured = dispatch_setup(&[CI, check]);
    configured.workflows.first_mut().unwrap().requirements = Box::new([
        raw::JobRequirements { job: copy_of(CI), labels: names(&[label]), needs: Box::new([]) },
        raw::JobRequirements { job: copy_of(check), labels: Box::new([]), needs: names(&[CI]) },
    ]);
    let mut h = Harness::with(Config { runner_labels: Some(Box::new([])), ..calm() }, configured);
    h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(MAIN, Box::new([]))).unwrap();
    let dependency = JobAttempt { job: 2, ..attempt() };
    for (attempt, state, labels) in
        [(attempt(), JobState::Waiting, names(&[label])), (dependency, JobState::Blocked, Box::new([]))]
    {
        assert_eq!(
            h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::JobState { attempt })),
            Ok(Answer::JobState { attempt, state, labels, step: None, cut: false }),
        );
    }
    let answer = h.call_neutral(&FACE, ADDRESS, PERSON, Op::Read(Read::Run { run: RUN })).unwrap();
    let Answer::Run(run) = answer else { panic!("the waiting run") };
    assert_eq!(run.state, RunState::Waiting);
    assert_eq!(run.jobs.len(), 2);
    for job in run.jobs {
        assert_eq!((job.state, job.steps), (RunState::Waiting, 0));
    }
}

const FIRST_LOG: &[u8] = b"abcdef";
const SECOND_LOG: &[u8] = b"uvwxyz0123";

fn logged(first: raw::StepStatus, second: raw::StepStatus) -> Harness {
    let mut h = dispatched(calm());
    h.settle();
    let id = h.domain.id(REPOSITORY);
    let repo = h.domain.repositories.get_mut(id).unwrap();
    let run = repo.dispatched.get_mut(&RUN).unwrap();
    let job = run.jobs.get_mut(0).unwrap();
    job.steps = Box::new([
        raw::Step { number: 0, name: copy_of(b"first"), status: first, log: copy_of(FIRST_LOG) },
        raw::Step { number: 1, name: copy_of(b"second"), status: second, log: copy_of(SECOND_LOG) },
    ]);
    h
}

fn log_read(attempt: JobAttempt, part: LogPart, max_bytes: u32) -> Op {
    Op::Read(Read::Job { attempt, max_bytes, part })
}

fn first_failure() -> Step {
    Step { number: 0, name: copy_of(b"first") }
}

#[test]
fn neutral_job_end_uses_only_the_first_failed_step() {
    let mut h = logged(raw::StepStatus::Failure, raw::StepStatus::Failure);
    let attempt = attempt();
    for (max, kept, truncated) in [(3, b"def".as_slice(), true), (6, FIRST_LOG, false)] {
        assert_eq!(
            h.call_neutral(&FACE, ADDRESS, PERSON, log_read(attempt, LogPart::End, max)),
            Ok(Answer::Job { attempt, step: Some(first_failure()), log: copy_of(kept), truncated }),
        );
    }
}

#[test]
fn neutral_job_start_reads_across_steps_and_keeps_failure() {
    let mut h = logged(raw::StepStatus::Failure, raw::StepStatus::Failure);
    let attempt = attempt();
    // Six bytes in the first step, then at most two of the second.
    let face = Face { bounds: crate::neutral::Bounds { answer_bytes: 8, ..FACE.bounds }, ..FACE };
    let requested = 16; // All sixteen log bytes requested; the face has room for eight.
    assert_eq!(
        h.call_neutral(&face, ADDRESS, PERSON, log_read(attempt, LogPart::Start, requested)),
        Ok(Answer::Job { attempt, step: Some(first_failure()), log: copy_of(b"abcdefuv"), truncated: true }),
    );
    assert_eq!(
        h.call_neutral(&FACE, ADDRESS, PERSON, log_read(attempt, LogPart::Start, requested)),
        Ok(Answer::Job { attempt, step: Some(first_failure()), log: copy_of(b"abcdefuvwxyz0123"), truncated: false }),
    );
}

#[test]
fn neutral_job_end_without_failure_spans_the_joined_suffix() {
    let mut h = logged(raw::StepStatus::Success, raw::StepStatus::Success);
    let attempt = attempt();
    let max = 12; // The last two bytes of the first step and the ten of the second.
    assert_eq!(
        h.call_neutral(&FACE, ADDRESS, PERSON, log_read(attempt, LogPart::End, max)),
        Ok(Answer::Job { attempt, step: None, log: copy_of(b"efuvwxyz0123"), truncated: true }),
    );
}

#[test]
fn neutral_rerun_replaces_the_served_log_attempt() {
    let mut h = dispatched(calm());
    h.settle();
    let old = attempt();
    h.call_neutral(&FACE, ADDRESS, ENGINE, Op::Write(Write::Rerun { attempt: old })).unwrap();
    h.settle();
    let next = JobAttempt { attempt: 2, ..old };
    let max = 1; // A passing job has no log, even with one byte of room.
    assert_eq!(h.call_neutral(&FACE, ADDRESS, PERSON, log_read(old, LogPart::End, max)), Err(Error::MissingJob));
    assert_eq!(
        h.call_neutral(&FACE, ADDRESS, PERSON, log_read(next, LogPart::End, max)),
        Ok(Answer::Job { attempt: next, step: None, log: Box::new([]), truncated: false }),
    );
}

#[test]
fn neutral_artifact_keeps_its_path_and_bounded_prefix() {
    let report = b"tests";
    let mut configured = dispatch_setup(&[report]);
    let workflow = configured.workflows.first_mut().unwrap();
    workflow.fails = names(&[b"alpha"]);
    workflow.report = Some(raw::Report { artifact: copy_of(report), format: raw::ReportFormat::Lines, deflate: true });
    let mut h = Harness::with(calm(), configured);
    h.call_neutral(&FACE, ADDRESS, ENGINE, dispatch(MAIN, Box::new([]))).unwrap();
    h.settle();
    // The full file is six bytes; use a tighter request, a tighter face, and a full read.
    for (answer_bytes, max_bytes, kept, truncated) in
        [(3, 2, b"al".as_slice(), true), (3, 6, b"alp".as_slice(), true), (6, 6, b"alpha\n".as_slice(), false)]
    {
        let face = Face { bounds: crate::neutral::Bounds { answer_bytes, ..FACE.bounds }, ..FACE };
        let op = Op::Read(Read::Artifact { run: RUN, name: copy_of(report), max_bytes });
        assert_eq!(
            h.call_neutral(&face, ADDRESS, PERSON, op),
            Ok(Answer::File {
                head: commit_bytes(FIRST),
                path: copy_of(b"failed.txt"),
                bytes: copy_of(kept),
                truncated
            }),
        );
    }
}
