//! The worker's cause of a failed job attempt, in the job history's words.
use crate::job_history::{answer, answered};
use jig_domain_core::engine::host as port;
use jig_domain_host as host;
use temper_engine_domain_forge::history::{JobFailure, JobOutcome};

fn failed(failure: host::JobFailure) -> port::Answer {
    port::Answer::Job(Box::new(host::JobEnding::Failed {
        failure,
        detail: b"job failed".as_slice().into(),
        work: host::Work { left: None, saved: None },
    }))
}

/// Each way a worker ends a job attempt names one outcome in the history.
#[test]
fn a_failed_job_attempt_names_its_workers_cause_in_the_history() {
    for (failure, outcome) in [
        (host::JobFailure::Failed, JobOutcome::Failed { class: JobFailure::Run }),
        (host::JobFailure::Deadline, JobOutcome::Timeout),
        (
            host::JobFailure::Undelivered(host::DeliveryOutcome::Failed),
            JobOutcome::Failed { class: JobFailure::Undelivered },
        ),
        (
            host::JobFailure::Undelivered(host::DeliveryOutcome::Refused),
            JobOutcome::Failed { class: JobFailure::Undelivered },
        ),
        (
            host::JobFailure::Unprepared(host::Preparation::Transient),
            JobOutcome::Failed { class: JobFailure::Unprepared },
        ),
        (host::JobFailure::Result, JobOutcome::Failed { class: JobFailure::Result }),
        (host::JobFailure::Unstarted, JobOutcome::Failed { class: JobFailure::Unstarted }),
        (host::JobFailure::Cancelled(host::Reason::Engine), JobOutcome::Cancelled),
        (host::JobFailure::Cancelled(host::Reason::Contact), JobOutcome::Lost),
        (host::JobFailure::Cancelled(host::Reason::Shutdown), JobOutcome::Lost),
    ] {
        let heard = answer(7, 2, &failed(failure));
        assert_eq!(answered(heard, 7, 2), Some(outcome), "{failure:?}");
    }
}

/// An answer speaks only for its own attempt, and only a failure is one.
#[test]
fn a_job_answer_speaks_only_for_its_own_attempt_and_only_a_failure_is_one() {
    let heard = answer(7, 2, &failed(host::JobFailure::Failed));
    assert!(answered(heard, 7, 2).is_some());
    assert_eq!(answered(heard, 7, 3), None, "another attempt");
    assert_eq!(answered(heard, 8, 2), None, "another task");
    assert_eq!(answered(None, 7, 2), None);
    let finished = port::Answer::Job(Box::new(host::JobEnding::Finished {
        result: b"{}".as_slice().into(),
        work: host::Work { left: None, saved: None },
    }));
    assert!(answer(7, 2, &finished).is_none(), "a finished job is no failure");
}
