//! Job evidence from the forge's run reads.
use super::{Box, Domain, List, Queue, Request, TierRow, p};
use crate::{ReceiptJob, ReceiptRun, TierAttempt, TierAttemptKey, TierAttemptPart, TierExecution, TierJobOutcome};
use crate::{TierJobReading, TierObservedJob};
use skein_forge::api::{Conclusion, Run};
use temper_engine_domain_forge_vocabulary::landing_log::ATTEMPTS_PER_READING;

// A run can have its first observation and up to 255 fault retries. A held
// tier is released by dispatching a fresh forge run, not by retrying this one.
const KEPT_KEYS: u32 = ATTEMPTS_PER_READING * 256;

pub(super) fn part(part: &p::Part) -> TierAttemptPart {
    match part {
        p::Part::Whole => TierAttemptPart::Whole,
        p::Part::Rerun { .. } => TierAttemptPart::Rerun,
        p::Part::Probe { .. } => TierAttemptPart::Probe,
    }
}

pub(super) fn read(row: &mut TierRow, run: &Run) {
    let kept = match row.job_reading.take() {
        Some(reading) if reading.execution.run.id == run.id => reading.kept,
        Some(_) | None => Box::new([]),
    };
    if run.jobs.is_empty() && kept.is_empty() {
        return;
    }
    let mut keys = List::with_capacity(ATTEMPTS_PER_READING);
    let mut jobs = List::with_capacity(ATTEMPTS_PER_READING);
    for job in &run.jobs {
        if jobs.len() == ATTEMPTS_PER_READING {
            break;
        }
        let key = TierAttemptKey { job: job.id, attempt: job.attempt };
        if !room(&key, &kept, keys.as_slice()) {
            continue;
        }
        let name = job.name.get(..job.name.len().min(256)).expect("bounded name").into();
        let outcome = match job.conclusion {
            Some(Conclusion::Success) => TierJobOutcome::Passed,
            Some(Conclusion::Failure) => TierJobOutcome::Failed,
            Some(Conclusion::Cancelled) => TierJobOutcome::Cancelled,
            Some(Conclusion::Skipped) => TierJobOutcome::Skipped,
            None => TierJobOutcome::Unfinished,
        };
        keys.push(key).expect("bounded job keys");
        jobs.push(TierObservedJob { job: ReceiptJob { job: job.id, attempt: job.attempt, name }, outcome })
            .expect("bounded jobs");
    }
    let execution =
        TierExecution { run: ReceiptRun { id: run.id, number: run.number, url: run.url.clone() }, commit: run.commit };
    row.job_reading = Some(TierJobReading { execution, jobs: jobs.into_boxed(), kept });
}

fn room(key: &TierAttemptKey, kept: &[TierAttemptKey], selected: &[TierAttemptKey]) -> bool {
    let mut count = 0_u32;
    for earlier in kept.iter().chain(selected) {
        if earlier.attempt == key.attempt {
            if earlier.job == key.job {
                return false;
            }
            count = count.saturating_add(1_u32);
        }
    }
    count < ATTEMPTS_PER_READING
}

pub(super) fn keep(d: &mut Domain, row: &mut TierRow, forge_run: Option<&Run>, fault: bool, out: &mut Queue<Request>) {
    let Some(run) = &row.record.run else { return };
    let Some(reading) = &mut row.job_reading else { return };
    let Some(forge_run) = forge_run else { return };
    if reading.execution.run.id != forge_run.id || reading.jobs.is_empty() {
        return;
    }
    let part = part(&run.part);
    let mut batch = List::with_capacity(ATTEMPTS_PER_READING);
    let mut waiting = List::with_capacity(ATTEMPTS_PER_READING);
    let length = u32::try_from(reading.kept.len()).expect("bounded kept keys").saturating_add(ATTEMPTS_PER_READING);
    let mut kept = List::with_capacity(length.min(KEPT_KEYS));
    for key in &reading.kept {
        kept.push(*key).expect("bounded kept keys");
    }
    for observed in core::mem::replace(&mut reading.jobs, Box::new([])) {
        if !fault && observed.outcome == TierJobOutcome::Unfinished {
            waiting.push(observed).expect("subset of the last read");
            continue;
        }
        let key = TierAttemptKey { job: observed.job.job, attempt: observed.job.attempt };
        if kept.push(key).is_err() {
            break;
        }
        batch
            .push(TierAttempt {
                tier: row.tier.clone(),
                run: run.number,
                part,
                execution: reading.execution.clone(),
                job: observed.job,
                outcome: observed.outcome,
            })
            .expect("subset of the last read");
    }
    reading.kept = kept.into_boxed();
    reading.jobs = waiting.into_boxed();
    if batch.is_empty() {
        return;
    }
    super::words::jobs(row, batch.as_slice());
    if row.goal.is_none() {
        crate::landing_log::keep_attempts(d, row.repository, batch.into_boxed(), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_forge::api::{Event, Repository, RunJob, RunState};

    const REPOSITORY: Repository = Repository { forge: 1, repository: 2 };
    const TIER: &[u8] = b"slow";
    const TIER_RUN: u64 = 2;
    const TIP: [u8; 32] = [7; 32];
    const PROBED: [u8; 32] = [6; 32];
    const ATTEMPT: u32 = 1;

    #[test]
    #[expect(clippy::disallowed_methods, reason = "the test constructs and selects attempt lines")]
    fn each_tier_part_keeps_its_api_job_pin() {
        let mut d = crate::tests::domain();
        let mut row = super::super::empty(REPOSITORY, TIER.into());
        row.record.run = Some(p::Run {
            number: TIER_RUN,
            tip: TIP,
            key: TIP,
            landings: Box::new([p::Landing { commit: PROBED, key: PROBED }, p::Landing { commit: TIP, key: TIP }]),
            part: p::Part::Whole,
            faults: 0,
            checks: None,
        });
        let failed_tests = || -> Box<[p::TestId]> { Box::new([b"suite.red".as_slice().into()]) };
        let rerun = p::Part::Rerun { failed: failed_tests() };
        let probe = p::Part::Probe {
            landing: 0,
            low: 0,
            high: 1,
            tests: p::Selection::Tests(failed_tests()),
            waiting: Box::new([]),
            finding: p::Finding {
                failing: p::Failures::Tests(failed_tests()),
                flakes: Box::new([]),
                blamed: Box::new([p::Blame::Cleared, p::Blame::Cleared]),
            },
        };
        let cases = [
            (p::Part::Whole, TierAttemptPart::Whole, "Judged run", TIP, "07", 71, 3, 81),
            (rerun, TierAttemptPart::Rerun, "Failed-test rerun", TIP, "07", 72, 4, 82),
            (probe, TierAttemptPart::Probe, "Bisection probe", PROBED, "06", 73, 5, 83),
        ];
        for (part, recorded, label, commit, hex, run_id, number, job_id) in cases {
            row.record.run.as_mut().expect("tier run").part = part;
            let url = format!("https://forge.example/run/{number}");
            let run = Run {
                id: run_id,
                number,
                workflow: b"slow.yml".as_slice().into(),
                commit,
                event: Event::Dispatch,
                actor: 7,
                state: RunState::Completed,
                conclusion: Some(Conclusion::Failure),
                url: url.as_bytes().into(),
                created: skein_lib::Time::ZERO,
                jobs: Box::new([RunJob {
                    id: job_id,
                    attempt: ATTEMPT,
                    name: b"test".as_slice().into(),
                    state: RunState::Completed,
                    conclusion: Some(Conclusion::Failure),
                    steps: 0,
                    step: None,
                }]),
            };
            read(&mut row, &run);
            keep(&mut d, &mut row, Some(&run), false, &mut Queue::uncapped());

            let kept = d.logged_attempts(REPOSITORY, TIER, TIER_RUN);
            let mut matching = kept.iter().filter(|attempt| attempt.part == recorded);
            let kept = matching.next().expect(label);
            assert!(matching.next().is_none(), "one retained attempt for {label}");
            assert_eq!(kept.execution.commit, commit, "{label}");
            assert_eq!((kept.execution.run.id, kept.execution.run.number), (run_id, number), "{label}");
            assert_eq!(kept.execution.run.url.as_ref(), url.as_bytes(), "{label}");
            assert_eq!((kept.job.job, kept.job.attempt), (job_id, ATTEMPT), "{label}");
            assert_eq!(kept.job.name.as_ref(), b"test", "{label}");
            assert_eq!(kept.outcome, TierJobOutcome::Failed, "{label}");
            let pin = format!(
                "{label} job test: attempt 1 failed; read_ci what=job commit={} run={run_id} job={job_id} attempt=1",
                hex.repeat(32)
            );
            let words = core::str::from_utf8(&row.job_observations).expect("UTF-8 job words");
            assert_eq!(words.lines().filter(|line| *line == pin).count(), 1, "{words}");
        }
        assert!(d.logged_attempts(REPOSITORY, TIER, TIER_RUN).iter().map(|a| a.part).eq([
            TierAttemptPart::Whole,
            TierAttemptPart::Rerun,
            TierAttemptPart::Probe,
        ]));
    }
}
