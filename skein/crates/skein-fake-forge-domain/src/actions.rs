//! Actions runs and jobs retained separately for commit CI and dispatches (testing/fakes/forge.md, 2.3).
use crate::api::{Answer, Check, Cue, Error, JobRef, What};
use crate::domain::Domain;
use crate::store::Repository;
use alloc::boxed::Box;
use skein_lib::bytes::copy_of;
use skein_lib::{Decimal, Id, List, Time, usize_of};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunEvent {
    Push,
    PullRequest,
    Dispatch,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunState {
    Running,
    Completed,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Conclusion {
    Success,
    Failure,
    Cancelled,
}

/// Why a pending job has not started (forge/job-state.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobWait {
    Runner,
    Needs,
}
/// A run's identity and current outcome (forge/forgejo-operations.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Run {
    pub id: u64,
    pub number: u64,
    pub commit: u64,
    pub workflow: Option<Box<[u8]>>,
    pub event: RunEvent,
    pub user: u64,
    pub cancelled_by: Option<u64>,
    pub state: RunState,
    pub wait: Option<JobWait>,
    pub conclusion: Option<Conclusion>,
    pub created: Time,
    pub inputs: Box<[crate::api::WorkflowInput]>,
}
/// A job at its latest attempt, with its own outcome and steps.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Job {
    pub id: u64,
    pub run: u64,
    pub index: u32,
    pub attempt: u32,
    pub name: Box<[u8]>,
    pub state: RunState,
    pub conclusion: Option<Conclusion>,
    pub steps: Box<[Step]>,
    pub labels: Box<[Box<[u8]>]>,
    pub needs: Box<[Box<[u8]>]>,
    pub wait: Option<JobWait>,
}
#[derive(Debug)]
pub(crate) struct Kept {
    pub(crate) run: Run,
    pub(crate) pull: Option<u64>,
    pub(crate) jobs: List<Job>,
    pub(crate) artifact: Option<crate::api::Artifact>,
}

pub(crate) fn start(domain: &mut Domain, id: Id<Repository>, commit: u64, user: u64, pull: Option<u64>, at: Time) {
    let repository = domain.repositories.get_mut(id).expect("a CI repository");
    domain.runs = domain.runs.checked_add(1).expect("run ids fit");
    repository.run_number = repository.run_number.checked_add(1).expect("run numbers fit");
    let run = Run {
        id: domain.runs,
        number: repository.run_number,
        commit,
        workflow: None,
        event: if pull.is_some() { RunEvent::PullRequest } else { RunEvent::Push },
        user,
        cancelled_by: None,
        state: RunState::Running,
        wait: None,
        conclusion: None,
        created: at,
        inputs: Box::new([]),
    };
    let capacity = u32::try_from(repository.checks.contexts.len()).expect("bounded contexts");
    let mut jobs = List::with_capacity(capacity);
    let mut previous: Option<&[u8]> = None;
    for (index, name) in repository.checks.contexts.iter().enumerate() {
        let needs: Box<[_]> = match previous {
            Some(need) => Box::new([copy_of(need)]),
            None => Box::new([]),
        };
        let wait = if previous.is_some() { Some(JobWait::Needs) } else { None };
        if repository.checks.sequence.is_some() {
            previous = Some(name);
        }
        domain.jobs = domain.jobs.checked_add(1).expect("job ids fit");
        jobs.push(Job {
            id: domain.jobs,
            run: run.id,
            index: u32::try_from(index).expect("bounded job index"),
            attempt: 1,
            name: copy_of(name),
            state: RunState::Running,
            conclusion: None,
            steps: Box::new([]),
            labels: Box::new([]),
            needs,
            wait,
        })
        .expect("one job per context");
    }
    repository.runs.insert(commit, Kept { run, pull, jobs, artifact: None }).expect("room for each retained CI commit");
}

pub(crate) fn rerun(domain: &mut Domain, id: Id<Repository>, commit: u64, context: u32) {
    let repository = domain.repositories.get_mut(id).expect("a CI repository");
    let kept = repository.runs.get_mut(&commit).expect("a CI run");
    kept.run.cancelled_by = None;
    let job = kept.jobs.get_mut(context).expect("a CI job");
    job.attempt = job.attempt.checked_add(1).expect("attempts fit");
    job.state = RunState::Running;
    job.conclusion = None;
    job.steps = Box::new([]);
    complete(kept);
}

pub(crate) fn verdict(repository: &mut Repository, commit: u64, context: u32, state: Check) {
    let kept = repository.runs.get_mut(&commit).expect("CI run");
    let job = kept.jobs.get_mut(context).expect("CI job");
    job.state = RunState::Completed;
    job.wait = None;
    job.conclusion = Some(match state {
        Check::Passed | Check::Skipped => Conclusion::Success,
        Check::Failed => Conclusion::Failure,
        Check::Pending => unreachable!("a verdict ends a job"),
    });
    // Commit CI steps are derived from its context and outcome when read.
    job.steps = Box::new([]);
    complete(kept);
}

pub(crate) fn complete(kept: &mut Kept) {
    let mut conclusion = Conclusion::Success;
    let mut pending = false;
    let mut running = false;
    let mut runner = false;
    for job in &kept.jobs {
        if job.state == RunState::Running {
            pending = true;
            match job.wait {
                None => running = true,
                Some(JobWait::Runner) => runner = true,
                Some(JobWait::Needs) => {}
            }
        }
        if job.conclusion != Some(Conclusion::Success) {
            conclusion = Conclusion::Failure;
        }
    }
    if pending {
        kept.run.state = RunState::Running;
        kept.run.conclusion = None;
        kept.run.wait = if running {
            None
        } else if runner {
            Some(JobWait::Runner)
        } else {
            Some(JobWait::Needs)
        };
    } else {
        kept.run.state = RunState::Completed;
        kept.run.wait = None;
        kept.run.conclusion = Some(if kept.run.cancelled_by.is_some() { Conclusion::Cancelled } else { conclusion });
    }
}

/// Whether there is no waiting or running work for this commit in the repository.
pub(crate) fn suite_idle(repository: &Repository, commit: u64) -> bool {
    if let Some(kept) = repository.runs.get(&commit)
        && kept.run.state == RunState::Running
    {
        return false;
    }
    for (_, kept) in &repository.dispatched {
        if kept.run.commit == commit && kept.run.state == RunState::Running {
            return false;
        }
    }
    true
}

pub(crate) fn runs(
    repository: &Repository,
    workflow: Option<&[u8]>,
    commit: Option<u64>,
    number: Option<u64>,
    page: u32,
    size: u32,
) -> Answer {
    let mut ordered = skein_lib::Map::with_capacity(repository.runs.len().saturating_add(repository.dispatched.len()));
    for source in [&repository.runs, &repository.dispatched] {
        for (_, kept) in source {
            let run = &kept.run;
            if let Some(workflow) = workflow
                && Some(workflow) != run.workflow.as_deref()
            {
                continue;
            }
            if let Some(commit) = commit
                && commit != run.commit
            {
                continue;
            }
            if let Some(number) = number
                && number != run.number
            {
                continue;
            }
            ordered.insert(u64::MAX.saturating_sub(run.number), run.id).expect("one key per run");
        }
    }
    let skip = u64::from(page.saturating_sub(1)).saturating_mul(u64::from(size));
    let mut answer = List::with_capacity(size);
    for (index, (_, id)) in ordered.iter().enumerate() {
        if u64::try_from(index).expect("bounded runs") < skip {
            continue;
        }
        if answer.room() == 0 {
            break;
        }
        answer.push(run(repository, *id).expect("indexed run").run.clone()).expect("page room");
    }
    Answer::Runs(answer.into_boxed())
}

pub(crate) fn run(repository: &Repository, id: u64) -> Result<&Kept, Error> {
    for source in [&repository.runs, &repository.dispatched] {
        for (_, kept) in source {
            if kept.run.id == id {
                return Ok(kept);
            }
        }
    }
    Err(Error::Missing(What::Job))
}

pub(crate) fn jobs(domain: &Domain, limits: &crate::Limits, repository: &Repository, id: u64) -> Result<Answer, Error> {
    let kept = run(repository, id)?;
    let mut answer = List::with_capacity(kept.jobs.len());
    for job in &kept.jobs {
        let view = view(domain, limits, repository, kept, job.clone());
        answer.push(view).expect("one entry per job");
    }
    Ok(Answer::Jobs(answer.into_boxed()))
}

/// Commit CI derives its steps on both the listing and the individual read.
pub(crate) fn view(domain: &Domain, limits: &crate::Limits, repository: &Repository, kept: &Kept, mut job: Job) -> Job {
    if kept.run.workflow.is_none() && job.wait.is_none() {
        let state = match job.conclusion {
            Some(Conclusion::Success) => Check::Passed,
            Some(Conclusion::Failure | Conclusion::Cancelled) => Check::Failed,
            None => Check::Pending,
        };
        let cue = crate::ci::effective(
            domain,
            kept.run.commit,
            &job.name,
            crate::ci::cue(&repository.checks, &job.name),
            kept.pull,
            limits,
        );
        let opening = repository.opening.get(usize_of(job.index)).expect("CI context");
        job.steps = if job.state == RunState::Running {
            running_steps(&job.name, cue.as_ref(), kept.pull, opening)
        } else {
            outcome_steps(
                &job.name,
                state,
                if job.conclusion == Some(Conclusion::Cancelled) {
                    Failing::NoStep
                } else {
                    *repository.failing.get(usize_of(job.index)).expect("CI context")
                },
                cue.as_ref(),
                kept.pull,
                opening,
            )
        };
    }
    job
}

pub(crate) fn latest(repository: &Repository, id: u64) -> Result<(u64, Job), Error> {
    for source in [&repository.runs, &repository.dispatched] {
        for (_, kept) in source {
            for job in &kept.jobs {
                if job.id == id {
                    return Ok((kept.run.commit, job.clone()));
                }
            }
        }
    }
    Err(Error::Missing(What::Job))
}

pub(crate) fn reference(repository: &Repository, commit: u64, context: &[u8]) -> Option<JobRef> {
    let reference = repository.statuses.get(&commit)?.get(context)?.job?;
    let kept = run(repository, reference.run).ok()?;
    for job in &kept.jobs {
        if job.id == reference.job && job.attempt == reference.attempt {
            return Some(reference);
        }
    }
    None
}

pub(crate) fn ci_reference(repository: &Repository, commit: u64, context: &[u8]) -> Option<JobRef> {
    let kept = repository.runs.get(&commit)?;
    for job in &kept.jobs {
        if job.name.as_ref() == context {
            return Some(JobRef { run: kept.run.id, job: job.id, attempt: job.attempt });
        }
    }
    None
}

pub(crate) fn link(repository: &Repository, commit: u64, context: &[u8]) -> Box<[u8]> {
    let Some(reference) = ci_reference(repository, commit, context) else { return Box::new([]) };
    let kept = run(repository, reference.run).expect("the reference's run");
    job_link(repository, &kept.run, reference.job)
}
pub(crate) fn job_link(repository: &Repository, run: &Run, id: u64) -> Box<[u8]> {
    let mut link = List::with_capacity(
        u32::try_from(repository.name.len()).expect("bounded name").checked_add(51).expect("bounded link"),
    );
    append(&mut link, b"/");
    append(&mut link, &repository.name);
    append(&mut link, b"/actions/runs/");
    append(&mut link, Decimal::of(run.number).as_bytes());
    append(&mut link, b"/jobs/");
    let kept = self::run(repository, run.id).expect("stored run");
    for job in &kept.jobs {
        if job.id == id {
            append(&mut link, Decimal::of(u64::from(job.index)).as_bytes());
        }
    }
    link.into_boxed()
}
fn append(out: &mut List<u8>, bytes: &[u8]) {
    for &byte in bytes {
        out.push(byte).expect("bounded bytes");
    }
}

pub(crate) fn running_steps(context: &[u8], cue: Option<&Cue>, pull: Option<u64>, opening: &[u8]) -> Box<[Step]> {
    let completed = steps(context, Failing::Workflow, cue, pull, opening);
    let mut running = List::with_capacity(2);
    for mut step in completed.into_iter().take(2) {
        if step.number == WORKFLOW_STEP {
            step.status = StepStatus::Running;
        }
        step.log = Box::new([]);
        running.push(step).expect("setup and workflow step");
    }
    running.into_boxed()
}

pub(crate) fn outcome_steps(
    context: &[u8],
    state: Check,
    failing: Failing,
    cue: Option<&Cue>,
    pull: Option<u64>,
    opening: &[u8],
) -> Box<[Step]> {
    let mut steps = steps(context, failing, cue, pull, opening);
    if state == Check::Passed || state == Check::Skipped {
        for step in &mut steps {
            step.status = StepStatus::Success;
            if opening.is_empty() || step.number != 0 {
                step.log = Box::new([]);
            }
        }
    }
    steps
}

/// Where a context's failed job fails, set by the scenario.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Failing {
    /// The workflow step and completion fail.
    Workflow,
    /// The runner fails before the workflow step.
    Setup,
    /// The workflow and completion are cancelled; no step fails.
    NoStep,
}

/// One step's Forgejo fields and its separately served log slice.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Step {
    pub number: u32,
    pub name: Box<[u8]>,
    pub status: StepStatus,
    pub log: Box<[u8]>,
}

/// A step's outcome, in the fake's vocabulary.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StepStatus {
    Running,
    Success,
    Failure,
    Cancelled,
}

/// The number of the job's one workflow step.
pub const WORKFLOW_STEP: u32 = 1;

pub(crate) fn steps(
    context: &[u8],
    failing: Failing,
    cue: Option<&Cue>,
    pull: Option<u64>,
    opening: &[u8],
) -> Box<[Step]> {
    let status = match failing {
        Failing::Workflow => StepStatus::Failure,
        Failing::Setup | Failing::NoStep => StepStatus::Cancelled,
    };
    Box::new([
        Step {
            number: 0,
            name: copy_of(b"Set up job"),
            status: if failing == Failing::Setup { StepStatus::Failure } else { StepStatus::Success },
            log: log(context, failing, cue, pull, Some(0), opening).expect("set-up log"),
        },
        Step {
            number: WORKFLOW_STEP,
            name: match cue {
                Some(Cue::PullFile { step, .. }) => copy_of(step),
                Some(Cue::Declared { .. }) => copy_of(context),
                Some(Cue::File { .. } | Cue::Message { .. } | Cue::Tests { .. }) | None => {
                    skein_lib::bytes::concat(&[b"Run ", context])
                }
            },
            status,
            log: log(context, failing, cue, pull, Some(1), opening).expect("workflow log"),
        },
        Step {
            number: 2,
            name: copy_of(b"Complete job"),
            status,
            log: log(context, failing, cue, pull, Some(2), opening).expect("completion log"),
        },
    ])
}

pub(crate) fn log(
    context: &[u8],
    failing: Failing,
    cue: Option<&Cue>,
    pull: Option<u64>,
    step: Option<u32>,
    opening: &[u8],
) -> Result<Box<[u8]>, Error> {
    if let Some(number) = step
        && number > 2
    {
        return Err(Error::Missing(What::Job));
    }
    let capacity = u32::try_from(context.len())
        .expect("bounded context")
        .checked_mul(6)
        .expect("bounded log")
        .checked_add(91)
        .expect("bounded log");
    let custom = match cue {
        Some(Cue::PullFile { log, .. }) => Some(crate::ci::template(log, pull)),
        Some(Cue::Declared { path }) => Some(skein_lib::bytes::concat(&[b"unreadable ", path])),
        Some(Cue::File { .. } | Cue::Message { .. } | Cue::Tests { .. }) | None => None,
    };
    let extra = match &custom {
        Some(line) => u32::try_from(line.len()).expect("bounded log").checked_add(1).expect("bounded log"),
        None => 0,
    };
    let capacity = capacity
        .checked_add(extra)
        .expect("bounded log")
        .checked_add(u32::try_from(opening.len()).expect("bounded opening"))
        .expect("bounded log and opening");
    let mut out = List::with_capacity(capacity);
    if step.is_none() || step == Some(0) {
        append(&mut out, opening);
        append(&mut out, b"set up ");
        append(&mut out, context);
        append(&mut out, b"\n");
    }
    if step.is_none() || step == Some(WORKFLOW_STEP) {
        for line in 0_u8..4 {
            append(&mut out, b"failing check ");
            append(&mut out, context);
            append(&mut out, b" ");
            out.push(b'0'.checked_add(line).expect("four lines")).expect("log capacity");
            append(&mut out, b"\n");
        }
    }
    if (step.is_none() || step == Some(WORKFLOW_STEP))
        && let Some(line) = &custom
    {
        append(&mut out, line);
        append(&mut out, b"\n");
    }
    if step.is_none() || step == Some(2) {
        append(&mut out, b"job ");
        append(&mut out, context);
        append(
            &mut out,
            match failing {
                Failing::Workflow | Failing::Setup => b" failed\n",
                Failing::NoStep => b" cancelled\n",
            },
        );
    }
    Ok(out.into_boxed())
}
