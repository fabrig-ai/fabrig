//! A change's merge job: what its history keeps and what it hands the resolution.
use super::*;
use crate::history::{self as h, Job, JobOutcome, JobStep};
use temper_engine_domain_forge_change::{Delegate, State, Status};

const JOB: u64 = 71;
const PUSHED: skein_forge::api::Commit = [9; 32];

/// A change whose merge job is its current delegate.
fn merging() -> Domain {
    let mut d = fixtures::connected_domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut d, Event::CatchUp);
    let mut row = fixtures::opening_row();
    row.pending = None;
    row.pull = Some(1);
    row.delegate = Some((JOB, Delegate::Merge { base: fixtures::BASE, from: Some(fixtures::HEAD) }));
    row.delegate_status = Status::Pending;
    row.change.last_head = Some(fixtures::HEAD);
    row.change.state = State::Resolving { requested: true, base: fixtures::BASE };
    outputs(&mut d, Event::Change { row });
    d
}

fn attempt(number: u32, outcome: Option<JobOutcome>) -> JobStep {
    JobStep { task: JOB, attempt: number, job: Job::Merge, outcome, head: None }
}

/// The history events this step saved, in order.
fn written(requests: &[Request]) -> Box<[h::Event]> {
    let mut events = skein_lib::List::uncapped();
    for request in requests {
        if let Request::Save { record: Stored::HistoryEvent(event), .. } = request {
            events.push(event.clone()).expect("room for test history");
        }
    }
    events.into_boxed()
}

fn heard(d: &mut Domain, job: JobStep) -> Box<[h::Event]> {
    written(&outputs(d, Event::JobHistory { task: fixtures::CHANGE, job }))
}

/// The branch read after the job's end: its pushed head pairs with the end.
fn read_back(d: &mut Domain, head: Option<skein_forge::api::Commit>) -> Box<[h::Event]> {
    let mut row = d.changes.get(&fixtures::CHANGE).unwrap().clone();
    let mut out = Queue::uncapped();
    job_history::merged(d, env().wall, &mut row, head, &mut out);
    d.changes.insert(fixtures::CHANGE, row).unwrap();
    written(&out.into_boxed())
}

fn ended(outcome: JobOutcome) -> h::What {
    h::What::JobEnded { job: Job::Merge, outcome }
}

/// Each claim and each ended attempt is one event; an end waits for the branch read that pairs its head.
#[test]
fn a_merge_jobs_attempts_are_recorded_by_claim_and_by_end_with_the_read_back_head() {
    for (outcome, branch, pushed) in [
        (JobOutcome::Done, PUSHED, Some(PUSHED)),
        (JobOutcome::Failed { class: h::JobFailure::Run }, fixtures::HEAD, None),
        (JobOutcome::Timeout, fixtures::HEAD, None),
        (JobOutcome::Cancelled, fixtures::HEAD, None),
        (JobOutcome::Lost, fixtures::HEAD, None),
        (JobOutcome::Conflict, fixtures::HEAD, None),
    ] {
        let mut d = merging();
        let first = heard(&mut d, attempt(1, None));
        let [claim] = first.as_ref() else { panic!("one claim: {first:?}") };
        assert_eq!(claim.what, h::What::Job { job: Job::Merge, task: JOB });
        assert_eq!((claim.head, claim.base), (Some(fixtures::HEAD), Some(fixtures::BASE)));
        assert_eq!((claim.operation, claim.attempt), (JOB, 1));
        assert_eq!(
            heard(&mut d, attempt(1, Some(outcome))).as_ref(),
            &[],
            "the end waits for its read-back: {outcome:?}"
        );
        assert!(!d.change(fixtures::CHANGE).unwrap().job.as_ref().unwrap().written);
        let second = read_back(&mut d, Some(branch));
        let [end] = second.as_ref() else { panic!("one end: {second:?}") };
        assert_eq!(end.what, ended(outcome));
        assert_eq!(end.head, pushed, "only a moved branch pairs a head: {outcome:?}");
        assert_eq!((end.operation, end.attempt), (claim.operation, claim.attempt));
        assert_eq!(read_back(&mut d, Some(PUSHED)).as_ref(), &[], "an end is written once");
        if outcome == JobOutcome::Done {
            continue;
        }
        let retry = heard(&mut d, attempt(2, None));
        let [claim] = retry.as_ref() else { panic!("a written end leaves only the next claim: {retry:?}") };
        assert_eq!((claim.operation, claim.attempt), (JOB, 2));
        assert_eq!(heard(&mut d, attempt(2, Some(JobOutcome::Done))).as_ref(), &[]);
        let done = read_back(&mut d, Some(PUSHED));
        let [end] = done.as_ref() else { panic!("one end: {done:?}") };
        assert_eq!(end.what, ended(JobOutcome::Done));
        assert_eq!((end.operation, end.attempt), (claim.operation, claim.attempt));
        assert_eq!(end.head, Some(PUSHED), "the pushed head is the one the branch read back");
    }
}

/// A claim over an attempt that never ended names it lost; a suspended one is no loss.
#[test]
fn a_claim_over_an_unended_attempt_names_it_lost_unless_it_was_suspended() {
    let mut d = merging();
    heard(&mut d, attempt(1, None));
    let second = heard(&mut d, attempt(2, None));
    let [lost, claim] = second.as_ref() else { panic!("the lost attempt and the claim: {second:?}") };
    assert_eq!((&lost.what, lost.attempt), (&ended(JobOutcome::Lost), 1));
    assert_eq!((claim.what.clone(), claim.attempt), (h::What::Job { job: Job::Merge, task: JOB }, 2));

    let mut d = merging();
    heard(&mut d, attempt(1, None));
    let suspended = outputs(&mut d, Event::JobSuspended { task: fixtures::CHANGE, child: JOB, attempt: 1 });
    assert_eq!(written(&suspended).as_ref(), &[]);
    assert!(d.change(fixtures::CHANGE).unwrap().job.is_none(), "a suspended attempt has no end to read back");
    let returned = heard(&mut d, attempt(2, None));
    let [claim] = returned.as_ref() else { panic!("only the claim: {returned:?}") };
    assert_eq!((claim.what.clone(), claim.attempt), (h::What::Job { job: Job::Merge, task: JOB }, 2));
    assert_eq!(heard(&mut d, attempt(2, Some(JobOutcome::Done))).as_ref(), &[]);
    let done = read_back(&mut d, None);
    let [end] = done.as_ref() else { panic!("one end after suspension: {done:?}") };
    assert_eq!(end.what, ended(JobOutcome::Done));
}

/// An end of another attempt, or of a job the change never claimed, moves nothing.
#[test]
fn a_merge_jobs_end_of_another_attempt_or_with_no_claim_is_not_recorded() {
    let mut d = merging();
    assert_eq!(heard(&mut d, attempt(1, Some(JobOutcome::Done))).as_ref(), &[]);
    assert!(d.change(fixtures::CHANGE).unwrap().job.is_none());
    heard(&mut d, attempt(2, None));
    assert_eq!(heard(&mut d, attempt(1, Some(JobOutcome::Done))).as_ref(), &[]);
    assert_eq!(d.change(fixtures::CHANGE).unwrap().job.as_ref().unwrap().step.outcome, None);
    assert_eq!(heard(&mut d, attempt(2, Some(JobOutcome::Timeout))).as_ref(), &[]);
    assert_eq!(heard(&mut d, attempt(2, Some(JobOutcome::Done))).as_ref(), &[], "the first end of an attempt stands");
    let saved = read_back(&mut d, None);
    let [end] = saved.as_ref() else { panic!("one end for the second attempt: {saved:?}") };
    assert_eq!(end.what, ended(JobOutcome::Timeout));
}

/// A merge job's words reach its resolution, whole or cut at the kind's result bound.
#[test]
fn a_merge_jobs_result_is_kept_for_its_resolution_within_the_kinds_result_bound() {
    const LEFT: &[u8] = b"{\"settled\":[],\"left\":[\"file\"]}";
    for (bound, status, words, kept) in [
        (Some(64), Status::Passed, LEFT, Some(LEFT)),
        (Some(8), Status::Passed, LEFT, Some(b"{\"settle".as_slice())),
        (None, Status::Passed, LEFT, Some(b"".as_slice())),
        (Some(64), Status::Failed, b"merge delivery refused".as_slice(), None),
    ] {
        let mut d = merging();
        if let Some(bound) = bound {
            d.merge_kind(4096, bound);
        }
        outputs(
            &mut d,
            Event::DelegateResult {
                task: fixtures::CHANGE,
                child: JOB,
                ended_at: None,
                status,
                review_verdict: false,
                no_change: false,
                flake: false,
                no_test: false,
                failed: status == Status::Failed,
                lost: false,
                cancelled: false,
                words: words.into(),
            },
        );
        let row = d.change(fixtures::CHANGE).unwrap();
        assert_eq!(row.merge_result.as_deref(), kept, "{bound:?}, {status:?}, {:?}", row.delegate_status);
        if status == Status::Failed {
            let account = row.producer_failure.as_deref().expect("a failed job holds");
            assert!(account.starts_with(b"its merge job, task 71, failed for good: merge delivery refused"));
        }
    }
}
