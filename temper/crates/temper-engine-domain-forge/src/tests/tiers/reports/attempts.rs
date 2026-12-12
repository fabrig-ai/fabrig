//! Tier job evidence and its retention (temper/docs/design/domain/after-landing-storage.md, 1).
use super::*;
use crate::{ReceiptJob, ReceiptRun, TierAttempt, TierAttemptPart, TierExecution, TierJobOutcome};

fn list(d: &mut Domain, run: &api::Run) {
    let mut listing = run.clone();
    listing.jobs = Box::new([]);
    answer(d, api::Answer::Runs { runs: Box::new([listing]), more: false });
}

fn job(id: u64, attempt: u32, conclusion: Option<api::Conclusion>) -> api::RunJob {
    api::RunJob {
        id,
        attempt,
        conclusion,
        state: if conclusion.is_some() { api::RunState::Completed } else { api::RunState::Running },
        name: b"test".as_slice().into(),
        steps: 0,
        step: None,
    }
}

fn restart(d: &Domain) -> Domain {
    let mut cold = restoring(None);
    outputs(&mut cold, Event::Restore { record: Stored::Tier(row(d).clone()) });
    outputs(&mut cold, Event::Restore { record: Stored::LandingLog(d.landing_log(REPO).unwrap().clone()) });
    outputs(&mut cold, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(&mut cold, Event::CatchUp);
    fresh_reads(&mut cold, BASE);
    cold
}

#[test]
fn a_fault_retry_keeps_old_and_new_attempts_once_across_restart() {
    let mut d = one();
    let mut fault = workflow(&d, api::Conclusion::Failure, Some(0));
    let setup = fault.jobs[0].clone();
    let stuck = job(JOB + 1, 1, None);
    fault.jobs = Box::new([setup, stuck.clone()]);
    list(&mut d, &fault);
    let out = answer(&mut d, api::Answer::Run(fault.clone()));
    let before = d.logged_attempts(REPO, TIER, 1);
    assert_eq!(
        before.iter().map(|a| (a.job.job, a.job.attempt, a.outcome)).collect::<Vec<_>>(),
        [(JOB, 1, TierJobOutcome::Failed), (JOB + 1, 1, TierJobOutcome::Unfinished),]
    );
    assert!(out.iter().any(|request| matches!(request, Request::Save { record: Stored::Tier(row), .. }
        if skein_lib::bytes::find(&row.job_observations, b"attempt 1 unfinished").is_some())));
    assert!(out.iter().any(|request| matches!(request, Request::Save { record: Stored::LandingLog(log), .. }
        if log.attempts == before)));

    let mut cold = restart(&d);
    let words = cold.tier_execution_words(TIER_TASK).unwrap();
    assert!(skein_lib::bytes::find(&words, b"Judged run job tests: attempt 1 failed;").is_some());
    let jobs = row(&cold).job_observations.clone();
    outputs(&mut cold, Event::TierWords { task: TIER_TASK, words, jobs });
    assert!(row(&cold).job_observations.is_empty(), "the task acknowledged its first attempt lines");
    assert_eq!(
        send(&mut cold, DISPATCH + 1),
        api::Write::Rerun { attempt: api::JobAttempt { head: fault.commit, run: fault.id, job: JOB, attempt: 1 } }
    );
    let mut pending = fault.clone();
    pending.state = api::RunState::Running;
    pending.conclusion = None;
    for _ in 0..2_u8 {
        answer(&mut cold, api::Answer::Run(pending.clone()));
        assert_eq!(cold.logged_attempts(REPO, TIER, 1), before);
        assert!(row(&cold).job_observations.is_empty());
    }
    let mut passed = fault;
    passed.conclusion = Some(api::Conclusion::Success);
    // The forge still lists the other job at attempt 1, now with a conclusion.
    passed.jobs =
        Box::new([job(JOB, 2, Some(api::Conclusion::Success)), job(stuck.id, 1, Some(api::Conclusion::Skipped))]);
    answer(&mut cold, api::Answer::Run(passed));
    let kept = cold.logged_attempts(REPO, TIER, 1);
    assert_eq!(&kept[..2], before.as_ref());
    assert_eq!(kept.len(), 3);
    assert_eq!(kept[2].execution, kept[0].execution);
    assert_eq!((kept[2].job.job, kept[2].job.attempt, kept[2].outcome), (JOB, 2, TierJobOutcome::Passed));
    let words = cold.tier_execution_words(TIER_TASK).unwrap();
    assert!(skein_lib::bytes::find(&words, b"Judged run job test: attempt 2 passed;").is_some());
    assert!(skein_lib::bytes::find(&words, b"attempt 1").is_none());
}

#[test]
fn a_fault_after_a_restarted_report_read_keeps_unfinished_jobs() {
    let mut d = one();
    let mut run = workflow(&d, api::Conclusion::Failure, Some(1));
    run.jobs = Box::new([run.jobs[0].clone(), job(JOB + 1, 1, None)]);
    list(&mut d, &run);
    answer(&mut d, api::Answer::Run(run));
    assert_eq!(d.logged_attempts(REPO, TIER, 1).len(), 1, "no unfinished job before the fault");
    let mut cold = restart(&d);
    report_error(&mut cold, api::Error::Missing);
    let attempts = cold.logged_attempts(REPO, TIER, 1);
    assert_eq!(
        attempts.iter().map(|a| a.outcome).collect::<Vec<_>>(),
        [TierJobOutcome::Failed, TierJobOutcome::Unfinished]
    );
    assert_eq!(attempts[1].job.job, JOB + 1);
}

#[test]
fn attempt_retention_keeps_sixteen_jobs_and_evicts_the_oldest_at_128() {
    let mut d = one();
    let mut run = workflow(&d, api::Conclusion::Success, None);
    // Seed eight observations with independent forge runs, filling the ring.
    for number in 1..=8 {
        let batch = (0..16)
            .map(|job| TierAttempt {
                tier: b"earlier".as_slice().into(),
                run: number,
                part: TierAttemptPart::Whole,
                execution: TierExecution { run: ReceiptRun { id: number, number, url: Box::new([]) }, commit: BASE },
                job: ReceiptJob { job, attempt: 1, name: b"earlier".as_slice().into() },
                outcome: TierJobOutcome::Passed,
            })
            .collect();
        landing_log::keep_attempts(&mut d, REPO, batch, &mut Queue::uncapped());
    }
    assert_eq!(d.landing_log(REPO).unwrap().attempts.len(), 128);
    let mut long_name = vec![b'x'; 257];
    long_name[0] = 0xff;
    run.jobs = (0..17)
        .map(|i| {
            let mut job = job(JOB + i, 1, Some(api::Conclusion::Success));
            job.name = long_name.clone().into_boxed_slice();
            job
        })
        .collect();
    list(&mut d, &run);
    answer(&mut d, api::Answer::Run(run));
    let kept = d.logged_attempts(REPO, TIER, 1);
    assert_eq!(kept.iter().map(|a| a.job.job).collect::<Vec<_>>(), (JOB..JOB + 16).collect::<Vec<_>>());
    assert!(d.logged_attempts(REPO, b"earlier", 1).is_empty());
    assert_eq!(d.landing_log(REPO).unwrap().attempts.len(), 128);
    assert_eq!(d.landing_log(REPO).unwrap().attempts[0].run, 2);
    assert_eq!(kept[0].job.name.len(), 256);
    let name = format!("Judged run job ?{}: attempt 1 passed;", "x".repeat(255));
    assert!(skein_lib::bytes::find(&d.tier_execution_words(TIER_TASK).unwrap(), name.as_bytes()).is_some());
}
