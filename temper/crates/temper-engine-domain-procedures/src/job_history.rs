//! Jobs' durable claim and inbox transitions (domain/landing-history.md, 2.2, 3.2).
use forge::history::{Job, JobFailure, JobOutcome, JobStep};
use jig_domain_core_vocabulary::tasks;
use skein_lib::Queue;
use temper_engine_domain_boundary::routing::Work;
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::job_history::{Answer, answered, has_left};

pub fn claimed(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    task: u64,
    attempt: u64,
    requester: tasks::Party,
    kind: u32,
) {
    let job = if kind == forge::PREPARE_KIND {
        Job::Prepare
    } else if kind == forge::MERGE_KIND {
        Job::Merge
    } else {
        return;
    };
    let tasks::Party::Task(owner) = requester else { return };
    if forge.landing(owner).is_none() && forge.change(owner).is_none() {
        return;
    }
    work.push(Work::Forge(forge::Event::JobHistory {
        task: owner,
        job: JobStep {
            task,
            attempt: u32::try_from(attempt).expect("job attempt fits history"),
            job,
            outcome: None,
            head: None,
        },
    }));
}

pub fn saved(forge: &forge::Domain, work: &mut Queue<Work>, record: &jig_domain_core::Record, answer: Option<Answer>) {
    let jig_domain_core::Record::Tasks(tasks::Stored::Ended(child)) = record else { return };
    let tasks::Party::Task(owner) = child.requester else { return };
    let job = match child.executor() {
        tasks::Executor::Job { kind } if kind == forge::PREPARE_KIND => Job::Prepare,
        tasks::Executor::Job { kind } if kind == forge::MERGE_KIND => Job::Merge,
        tasks::Executor::Agent { .. }
        | tasks::Executor::Procedure { .. }
        | tasks::Executor::Person(_)
        | tasks::Executor::Job { .. } => return,
    };
    let outcome = match &child.phase {
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Job { bytes })) => match job {
            Job::Prepare => {
                let Some(row) = forge.landing(owner) else { return };
                match forge::preparation::outcomes(
                    bytes,
                    u32::try_from(row.landing.members.len()).expect("bounded members"),
                ) {
                    Some(outcomes) => {
                        let mut conflict = false;
                        for outcome in outcomes {
                            conflict |= outcome.outcome != temper_engine_domain_forge_landing::Outcome::Combined;
                        }
                        if conflict { JobOutcome::Conflict } else { JobOutcome::Done }
                    }
                    None => JobOutcome::Failed { class: JobFailure::Unknown },
                }
            }
            Job::Merge => {
                if has_left(bytes) {
                    JobOutcome::Conflict
                } else {
                    JobOutcome::Done
                }
            }
        },
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) => JobOutcome::Cancelled,
        tasks::Phase::Ended(tasks::Ending::Failed { .. } | tasks::Ending::Done(_)) => {
            answered(answer, child.number, child.attempt).unwrap_or(JobOutcome::Failed { class: JobFailure::Unknown })
        }
        tasks::Phase::Active(_) | tasks::Phase::Waiting | tasks::Phase::Closing(_) | tasks::Phase::Held { .. } => {
            return;
        }
    };
    work.push(Work::Forge(forge::Event::JobHistory {
        task: owner,
        job: JobStep {
            task: child.number,
            attempt: u32::try_from(child.attempt).expect("job attempt fits history"),
            job,
            outcome: Some(outcome),
            head: None,
        },
    }));
}
pub fn attempt_ended(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    row: &tasks::AttemptRow,
    answer: Option<Answer>,
    requester: tasks::Party,
    executor: tasks::Executor,
) {
    let tasks::Party::Task(owner) = requester else { return };
    let job = match executor {
        tasks::Executor::Job { kind } if kind == forge::PREPARE_KIND => Job::Prepare,
        tasks::Executor::Job { kind } if kind == forge::MERGE_KIND => Job::Merge,
        tasks::Executor::Agent { .. }
        | tasks::Executor::Procedure { .. }
        | tasks::Executor::Person(_)
        | tasks::Executor::Job { .. } => return,
    };
    if let Some(tasks::EndKind::Suspended { .. }) = row.end {
        work.push(Work::Forge(forge::Event::JobSuspended {
            task: owner,
            child: row.task,
            attempt: u32::try_from(row.attempt).expect("job attempt fits history"),
        }));
        return;
    }
    let outcome = match answered(answer, row.task, row.attempt) {
        Some(outcome) => outcome,
        None => match row.end {
            Some(tasks::EndKind::Finished | tasks::EndKind::Suspended { .. }) => return,
            Some(tasks::EndKind::Cancelled) => JobOutcome::Cancelled,
            Some(tasks::EndKind::Failed { class: tasks::Class::Lost, .. }) => JobOutcome::Lost,
            Some(tasks::EndKind::Failed { .. } | tasks::EndKind::Refused | tasks::EndKind::Parked) => {
                JobOutcome::Failed { class: JobFailure::Unknown }
            }
            None => match forge.procedure_context(owner) {
                Some(context) if cancelled(context, row.task) => JobOutcome::Cancelled,
                Some(_) | None => JobOutcome::Failed { class: JobFailure::Unknown },
            },
        },
    };
    work.push(Work::Forge(forge::Event::JobHistory {
        task: owner,
        job: JobStep {
            task: row.task,
            attempt: u32::try_from(row.attempt).expect("job attempt fits history"),
            job,
            outcome: Some(outcome),
            head: None,
        },
    }));
}
#[expect(clippy::match_like_matches_macro, reason = "step code uses explicit phase patterns")]
fn cancelled(context: &tasks::RunContext, task: u64) -> bool {
    if let Some(
        tasks::Phase::Closing(tasks::Closing { ending: tasks::Ending::Cancelled { .. }, .. })
        | tasks::Phase::Ended(tasks::Ending::Cancelled { .. }),
    ) = super::landing::delegate_phase(context, task)
    {
        true
    } else {
        false
    }
}
