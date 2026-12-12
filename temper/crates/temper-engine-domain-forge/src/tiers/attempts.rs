//! Job evidence from the forge's run reads (temper/docs/design/domain/after-landing-runs.md, 3).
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
