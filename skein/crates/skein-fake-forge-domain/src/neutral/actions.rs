//! Neutral Actions run and job calls.

use alloc::boxed::Box;

use skein_forge::api::{self, Answer, Error, JobAttempt, LogPart, Op, Read, Write};
use skein_lib::bytes::{concat, copy_of};
use skein_lib::{Decimal, List, Writer, usize_of};

use super::Bounds;
use crate::api as raw;
use crate::{Config, Domain, commit_bytes, commit_count};

#[derive(Debug)]
pub(super) enum View {
    Checks { head: api::Commit },
    Job { attempt: JobAttempt, part: LogPart, cap: usize },
    JobState { attempt: JobAttempt },
    Runs,
    Run,
    Artifact { cap: usize },
    Done,
}

pub(super) fn prepare(op: Op, bounds: Bounds, config: &Config) -> Result<(raw::Op, View), Error> {
    let (read, view) = match op {
        Op::Read(Read::Checks { commit: head }) => {
            let commit = commit_count(&head).ok_or(Error::Missing)?;
            (raw::Read::Checks { commit }, View::Checks { head })
        }
        Op::Read(Read::Job { attempt, max_bytes, part }) => (
            raw::Read::Job { job: attempt.job },
            View::Job { attempt, part, cap: usize_of(max_bytes.min(bounds.answer_bytes)) },
        ),
        Op::Read(Read::JobState { attempt }) => (raw::Read::Job { job: attempt.job }, View::JobState { attempt }),
        Op::Read(Read::Runs { workflow, commit, page }) => {
            let commit = commit_count(&commit).ok_or(Error::Missing)?;
            (
                raw::Read::Runs {
                    workflow: Some(workflow),
                    commit: Some(commit),
                    number: None,
                    page,
                    limit: bounds.rows,
                },
                View::Runs,
            )
        }
        Op::Read(Read::Run { run }) => (raw::Read::Run { run }, View::Run),
        Op::Read(Read::Artifact { run, name, max_bytes }) => {
            (raw::Read::Artifact { run, name }, View::Artifact { cap: usize_of(max_bytes.min(bounds.answer_bytes)) })
        }
        Op::Write(Write::Dispatch { workflow, branch, inputs }) => {
            let inputs = dispatch_inputs(inputs, config.limits.contexts)?;
            return Ok((raw::Op::Write(raw::Write::Dispatch { workflow, branch, inputs }), View::Done));
        }
        Op::Write(Write::Rerun { attempt }) => {
            return Ok((raw::Op::Write(raw::Write::Rerun { job: attempt.job }), View::Done));
        }
        Op::Read(
            Read::Locate { .. }
            | Read::Protection { .. }
            | Read::Settings
            | Read::Permission { .. }
            | Read::Collaborators { .. }
            | Read::Items { .. }
            | Read::Item { .. }
            | Read::Pull { .. }
            | Read::PullFor { .. }
            | Read::Reviews { .. }
            | Read::Remarks { .. }
            | Read::Statuses { .. }
            | Read::Branch { .. }
            | Read::Ref { .. }
            | Read::Branches { .. }
            | Read::PullFiles { .. }
            | Read::Compare { .. }
            | Read::File { .. }
            | Read::Tree { .. }
            | Read::History { .. }
            | Read::Commits { .. },
        )
        | Op::Write(
            Write::CreateIssue { .. }
            | Write::OpenPull { .. }
            | Write::Post { .. }
            | Write::Review { .. }
            | Write::Edit { .. }
            | Write::SetReviewers { .. }
            | Write::Close { .. }
            | Write::Reopen { .. }
            | Write::Merge { .. }
            | Write::Update { .. }
            | Write::Status { .. }
            | Write::CreateBranch { .. }
            | Write::DeleteBranch { .. },
        ) => return Err(Error::Refused),
    };
    Ok((raw::Op::Read(read), view))
}

fn dispatch_inputs(inputs: Box<[api::Input]>, limit: u32) -> Result<Box<[raw::WorkflowInput]>, Error> {
    if inputs.len() > usize_of(limit) {
        return Err(Error::TooLarge(api::Excess::unnamed()));
    }
    let mut pairs = List::allocated(u32::try_from(inputs.len()).expect("input count fits the limit"));
    for input in inputs {
        pairs.push((input.name, input.value)).expect("one pair per input");
    }
    Ok(pairs.into_boxed())
}

pub(super) fn answer(
    view: View,
    answer: raw::Answer,
    bounds: Bounds,
    _actor: u64,
    repository: &[u8],
    domain: &Domain,
    config: &Config,
) -> Result<Answer, Error> {
    match (view, answer) {
        (View::Checks { head }, raw::Answer::Checks(rows)) => Ok(checks(head, rows)),
        (View::Job { attempt, part, cap }, raw::Answer::Job { job, steps }) => {
            if job.attempt != attempt.attempt {
                return Err(Error::MissingJob);
            }
            Ok(job_log(attempt, &steps, part, cap))
        }
        (View::JobState { attempt }, raw::Answer::Job { job, steps }) => Ok(job_state(attempt, job, &steps)),
        (View::Runs, raw::Answer::Runs(runs)) => Ok(list_runs(runs, bounds.rows, repository)),
        (View::Run, raw::Answer::Run(run)) => {
            let mut view = run_view(run, repository);
            view.jobs = run_jobs(domain, config, repository, view.id)?;
            Ok(Answer::Run(view))
        }
        (View::Artifact { cap }, raw::Answer::Artifact { commit, artifact }) => {
            let kept = artifact.bytes.len().min(cap);
            Ok(Answer::File {
                head: commit_bytes(commit),
                path: artifact.path,
                bytes: copy_of(artifact.bytes.get(..kept).expect("bounded artifact prefix")),
                truncated: kept < artifact.bytes.len(),
            })
        }
        (View::Done, raw::Answer::Done) => Ok(Answer::Done),
        (
            View::Checks { .. }
            | View::Job { .. }
            | View::JobState { .. }
            | View::Runs
            | View::Run
            | View::Artifact { .. }
            | View::Done,
            raw::Answer::Checks(_)
            | raw::Answer::Job { .. }
            | raw::Answer::Runs(_)
            | raw::Answer::Run(_)
            | raw::Answer::Artifact { .. }
            | raw::Answer::Done
            | raw::Answer::Located { .. }
            | raw::Answer::Settings(_)
            | raw::Answer::Protection(_)
            | raw::Answer::Permission(_)
            | raw::Answer::Collaborators(_)
            | raw::Answer::Copied { .. }
            | raw::Answer::Artifacts(_)
            | raw::Answer::Commits { .. }
            | raw::Answer::Items { .. }
            | raw::Answer::Item { .. }
            | raw::Answer::Pull(_)
            | raw::Answer::Pulls(_)
            | raw::Answer::Comments(_)
            | raw::Answer::Jobs(_)
            | raw::Answer::PullFiles { .. }
            | raw::Answer::Comparison { .. }
            | raw::Answer::Statuses(_)
            | raw::Answer::Comment { .. }
            | raw::Answer::Dependencies(_)
            | raw::Answer::Labels(_)
            | raw::Answer::Commit(_)
            | raw::Answer::Tree(_)
            | raw::Answer::GitTree { .. }
            | raw::Answer::File(_)
            | raw::Answer::Directory(_)
            | raw::Answer::Pages { .. }
            | raw::Answer::Page(_)
            | raw::Answer::Created(_)
            | raw::Answer::Commented(_)
            | raw::Answer::Reviewed(_)
            | raw::Answer::Merged(_)
            | raw::Answer::Revision(_)
            | raw::Answer::Cloned { .. }
            | raw::Answer::Pushed(_)
            | raw::Answer::Branch(_)
            | raw::Answer::PushNew { .. },
        ) => Err(Error::InvalidAnswer),
    }
}

#[expect(clippy::manual_map, reason = "step code spells out the optional attempt without a closure")]
fn checks(head: api::Commit, rows: Box<[raw::CheckSummary]>) -> Answer {
    let mut checks = List::allocated(u32::try_from(rows.len()).expect("bounded check contexts"));
    for row in rows {
        let check = match row.status.state {
            raw::Check::Pending => api::Check::Pending,
            raw::Check::Passed | raw::Check::Skipped => api::Check::Passed,
            raw::Check::Failed => api::Check::Failed,
        };
        let job = match row.job {
            Some(job) => Some(JobAttempt { head, run: job.run, job: job.job, attempt: job.attempt }),
            None => None,
        };
        checks
            .push(api::Status {
                at: row.status.at,
                context: row.status.context,
                check,
                description: row.description,
                url: row.link,
                job,
            })
            .expect("one status per check");
    }
    Answer::Checks(checks.into_boxed())
}

fn job_state(attempt: JobAttempt, job: raw::Job, steps: &[raw::Step]) -> Answer {
    let state = match job.wait {
        Some(raw::JobWait::Runner) => api::JobState::Waiting,
        Some(raw::JobWait::Needs) => api::JobState::Blocked,
        None => match job.state {
            raw::RunState::Running => api::JobState::Running,
            raw::RunState::Completed => api::JobState::Completed,
        },
    };
    let step = step_view(first_step(steps, raw::StepStatus::Running));
    Answer::JobState { attempt, state, labels: job.labels, step, cut: false }
}

#[expect(clippy::manual_find, reason = "step code scans the steps without a closure")]
fn first_step(steps: &[raw::Step], status: raw::StepStatus) -> Option<&raw::Step> {
    for step in steps {
        if step.status == status {
            return Some(step);
        }
    }
    None
}

#[expect(clippy::manual_map, reason = "step code spells out the optional step without a closure")]
fn step_view(step: Option<&raw::Step>) -> Option<api::Step> {
    match step {
        Some(step) => Some(api::Step { number: step.number, name: copy_of(&step.name) }),
        None => None,
    }
}

fn job_log(attempt: JobAttempt, steps: &[raw::Step], part: LogPart, cap: usize) -> Answer {
    let failed = first_step(steps, raw::StepStatus::Failure);
    let source = match (part, failed) {
        (LogPart::End, Some(step)) => core::slice::from_ref(step),
        (LogPart::End, None) | (LogPart::Start, Some(_) | None) => steps,
    };
    let mut total = 0_usize;
    for step in source {
        total = total.saturating_add(step.log.len());
    }
    let size = total.min(cap);
    let skip = match part {
        LogPart::Start => 0,
        LogPart::End => total.saturating_sub(size),
    };
    Answer::Job { attempt, step: step_view(failed), log: log_window(source, skip, size), truncated: size < total }
}

/// The selected byte window of the step logs, without joining the whole job into a buffer.
fn log_window(steps: &[raw::Step], mut skip: usize, mut left: usize) -> Box<[u8]> {
    let mut out = Writer::new(left);
    for step in steps {
        if left == 0 {
            break;
        }
        let start = skip.min(step.log.len());
        skip = skip.saturating_sub(start);
        let take = step.log.len().saturating_sub(start).min(left);
        let bytes = step.log.get(start..start.saturating_add(take)).expect("window within this step");
        out.put(bytes).expect("measured log window");
        left = left.saturating_sub(take);
    }
    out.finish()
}

fn list_runs(runs: Box<[raw::Run]>, rows: u32, repository: &[u8]) -> Answer {
    // As with the Forgejo page, a full page permits a continuation.
    let more = rows != 0 && runs.len() == usize_of(rows);
    let mut page = List::allocated(u32::try_from(runs.len()).expect("bounded run page"));
    for run in runs {
        page.push(run_view(run, repository)).expect("one projection per run");
    }
    Answer::Runs { runs: page.into_boxed(), more }
}

fn run_view(run: raw::Run, repository: &[u8]) -> api::Run {
    let number = Decimal::of(run.number);
    api::Run {
        id: run.id,
        number: run.number,
        commit: commit_bytes(run.commit),
        workflow: match run.workflow {
            Some(file) => file,
            None => copy_of(b"ci"),
        },
        event: match run.event {
            raw::RunEvent::Push | raw::RunEvent::PullRequest => api::Event::Other,
            raw::RunEvent::Dispatch => api::Event::Dispatch,
        },
        actor: run.user,
        state: run_state(run.state, run.wait),
        conclusion: conclusion(run.conclusion),
        url: concat(&[b"http://forge/", repository, b"/actions/runs/", number.as_bytes()]),
        created: run.created,
        jobs: Box::new([]),
    }
}

fn run_jobs(domain: &Domain, config: &Config, repository: &[u8], run: u64) -> Result<Box<[api::RunJob]>, Error> {
    let id = *domain.names.get(repository).ok_or(Error::Missing)?;
    let repository = domain.repositories.get(id).ok_or(Error::Missing)?;
    let kept = crate::actions::run(repository, run).or(Err(Error::MissingJob))?;
    let mut jobs = List::allocated(kept.jobs.len());
    for job in &kept.jobs {
        let (steps, step) = if job.conclusion == Some(raw::Conclusion::Failure) {
            // Commit CI derives its steps on read; dispatched jobs already have them.
            if kept.run.workflow.is_none() {
                let view = crate::actions::view(domain, &config.limits, repository, kept, job.clone());
                failed_steps(&view.steps)
            } else {
                failed_steps(&job.steps)
            }
        } else {
            (0, None)
        };
        jobs.push(api::RunJob {
            id: job.id,
            name: copy_of(&job.name),
            attempt: job.attempt,
            state: run_state(job.state, job.wait),
            conclusion: conclusion(job.conclusion),
            steps,
            step,
        })
        .expect("one projection per job");
    }
    Ok(jobs.into_boxed())
}

fn failed_steps(steps: &[raw::Step]) -> (u32, Option<api::Step>) {
    (u32::try_from(steps.len()).expect("bounded job steps"), step_view(first_step(steps, raw::StepStatus::Failure)))
}

fn run_state(state: raw::RunState, wait: Option<raw::JobWait>) -> api::RunState {
    if wait.is_some() {
        return api::RunState::Waiting;
    }
    match state {
        raw::RunState::Running => api::RunState::Running,
        raw::RunState::Completed => api::RunState::Completed,
    }
}

fn conclusion(conclusion: Option<raw::Conclusion>) -> Option<api::Conclusion> {
    match conclusion {
        Some(raw::Conclusion::Success) => Some(api::Conclusion::Success),
        Some(raw::Conclusion::Failure) => Some(api::Conclusion::Failure),
        Some(raw::Conclusion::Cancelled) => Some(api::Conclusion::Cancelled),
        None => None,
    }
}
