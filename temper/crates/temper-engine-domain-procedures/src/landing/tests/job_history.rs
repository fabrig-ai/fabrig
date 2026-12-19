//! A job's durable end is read from the child's stored row, after the child has left the live set.
use super::{forge, preparation::turn_landing, restore};
use crate::job_history::{attempt_ended, claimed, saved};
use forge::history::{Job, JobFailure, JobOutcome, JobStep};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Queue;
use temper_engine_domain_boundary::routing::Work;

const CHILD: u64 = 100;
const ATTEMPT: u64 = 2;
const COMBINED: &[u8] = br#"{"combined":[{"member":1,"by":"merge"}]}"#;
const CONFLICT: &[u8] = br#"{"conflicts":[{"member":1,"with":"branch","files":["code"]}]}"#;

/// The one history word the owner hears, or none.
fn heard(mut work: Queue<Work>, owner: u64, expected: Option<JobStep>) {
    let Some(step) = expected else {
        assert!(work.pop().is_none(), "no history word");
        return;
    };
    let Some(Work::Forge(forge::Event::JobHistory { task, job })) = work.pop() else { panic!("a history word") };
    assert_eq!((task, job), (owner, step));
    assert!(work.pop().is_none(), "one history word");
}

fn started(job: Job) -> JobStep {
    JobStep { task: CHILD, attempt: 2, job, outcome: None, head: None }
}

fn ended(job: Job, outcome: JobOutcome) -> JobStep {
    JobStep { outcome: Some(outcome), ..started(job) }
}

#[test]
fn an_ended_job_child_is_read_back_from_its_stored_row() {
    let (mut forge, env, row, jig) = turn_landing();
    let owner = row.landing.task;
    restore(&mut forge, &env, forge::Stored::Landing(row));
    let job = |bytes: &[u8]| tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes: bytes.into() }));
    let cancelled = tasks::Phase::Ended(tasks::Ending::Cancelled {
        by: tasks::Party::Deployment { project: 1 },
        at: skein_lib::Wall::EPOCH,
        reason: Box::new([]),
        result: None,
    });
    let unreadable = JobOutcome::Failed { class: JobFailure::Unknown };
    for (kind, phase, expected) in [
        (forge::PREPARE_KIND, job(COMBINED), Some(ended(Job::Prepare, JobOutcome::Done))),
        (forge::PREPARE_KIND, job(CONFLICT), Some(ended(Job::Prepare, JobOutcome::Conflict))),
        (forge::PREPARE_KIND, job(b"unreadable"), Some(ended(Job::Prepare, unreadable))),
        (forge::PREPARE_KIND, cancelled.clone(), Some(ended(Job::Prepare, JobOutcome::Cancelled))),
        (forge::MERGE_KIND, job(br#"{"left":["file"]}"#), Some(ended(Job::Merge, JobOutcome::Conflict))),
        (forge::MERGE_KIND, job(br#"{"left":[]}"#), Some(ended(Job::Merge, JobOutcome::Done))),
        (forge::MERGE_KIND, cancelled, Some(ended(Job::Merge, JobOutcome::Cancelled))),
        (forge::MERGE_KIND, tasks::Phase::Active(tasks::Active::Due), None),
        (forge::LAND_KIND, job(COMBINED), None),
    ] {
        let mut child = jig.task(owner).expect("the landing's task row").clone();
        child.number = CHILD;
        child.attempt = ATTEMPT;
        child.requester = tasks::Party::Task(owner);
        child.part = tasks::ExecutorPart::Job(tasks::JobPart { kind, run: tasks::HostedRun::initial() });
        child.phase = phase;
        let mut work = Queue::uncapped();
        saved(&forge, &mut work, &jig_domain_core::Record::Tasks(tasks::Stored::Ended(Box::new(child))), None);
        heard(work, owner, expected);
    }
}

#[test]
fn a_claimed_prepare_or_merge_job_starts_its_owners_history_and_no_other_does() {
    let (mut forge, env, row, _) = turn_landing();
    let owner = row.landing.task;
    restore(&mut forge, &env, forge::Stored::Landing(row));
    for (kind, requester, expected) in [
        (forge::PREPARE_KIND, tasks::Party::Task(owner), Some(started(Job::Prepare))),
        (forge::MERGE_KIND, tasks::Party::Task(owner), Some(started(Job::Merge))),
        (forge::LAND_KIND, tasks::Party::Task(owner), None),
        (forge::PREPARE_KIND, tasks::Party::Task(owner + 1), None),
        (forge::PREPARE_KIND, tasks::Party::Person(1), None),
    ] {
        let mut work = Queue::uncapped();
        claimed(&forge, &mut work, CHILD, ATTEMPT, requester, kind);
        heard(work, owner, expected);
    }
}

#[test]
fn an_ended_job_attempt_is_named_by_the_cores_end_when_no_worker_answered() {
    let (mut forge, env, row, _) = turn_landing();
    let owner = row.landing.task;
    restore(&mut forge, &env, forge::Stored::Landing(row));
    let failed = |class| tasks::EndKind::Failed { class, invalid_result: None, unreadable: None };
    let unknown = JobOutcome::Failed { class: JobFailure::Unknown };
    for (end, expected) in [
        (tasks::EndKind::Cancelled, Some(ended(Job::Merge, JobOutcome::Cancelled))),
        (failed(tasks::Class::Lost), Some(ended(Job::Merge, JobOutcome::Lost))),
        (failed(tasks::Class::Run), Some(ended(Job::Merge, unknown))),
        (tasks::EndKind::Refused, Some(ended(Job::Merge, unknown))),
        (tasks::EndKind::Finished, None),
    ] {
        let attempt = tasks::AttemptRow {
            task: CHILD,
            attempt: ATTEMPT,
            claimed: None,
            started: None,
            ended: Some(skein_lib::Wall::EPOCH),
            end: Some(end.clone()),
            phases: None,
            sources: None,
        };
        let mut work = Queue::uncapped();
        let executor = tasks::Executor::Job { kind: forge::MERGE_KIND };
        attempt_ended(&forge, &mut work, &attempt, None, tasks::Party::Task(owner), executor);
        heard(work, owner, expected);
    }
}

/// A worker that stopped the attempt keeps its claim open: nothing is named, and the owner drops it.
#[test]
fn a_suspended_job_attempt_tells_its_owner_to_drop_the_claim_and_names_no_end() {
    let (mut forge, env, row, _) = turn_landing();
    let owner = row.landing.task;
    restore(&mut forge, &env, forge::Stored::Landing(row));
    let attempt = tasks::AttemptRow {
        task: CHILD,
        attempt: ATTEMPT,
        claimed: None,
        started: None,
        ended: Some(skein_lib::Wall::EPOCH),
        end: Some(tasks::EndKind::Suspended { worker: 1, why: tasks::SuspendWhy::Stopped }),
        phases: None,
        sources: None,
    };
    let mut work = Queue::uncapped();
    let executor = tasks::Executor::Job { kind: forge::MERGE_KIND };
    attempt_ended(&forge, &mut work, &attempt, None, tasks::Party::Task(owner), executor);
    let Some(Work::Forge(forge::Event::JobSuspended { task, child, attempt })) = work.pop() else {
        panic!("the owner is told")
    };
    assert_eq!((task, child, attempt), (owner, CHILD, 2));
    assert!(work.pop().is_none());
    // Another executor's attempt is none of the history's.
    let mut work = Queue::uncapped();
    let other = tasks::Executor::Job { kind: forge::LAND_KIND };
    let row = tasks::AttemptRow {
        task: CHILD,
        attempt: 2,
        claimed: None,
        started: None,
        ended: None,
        end: None,
        phases: None,
        sources: None,
    };
    attempt_ended(&forge, &mut work, &row, None, tasks::Party::Task(owner), other);
    assert!(work.pop().is_none());
}
