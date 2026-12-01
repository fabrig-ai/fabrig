//! Shared workflow following, independent of its owning procedure (domain/landing-proof.md, 2).
//! An outage spends no unseen lifetime (temper/docs/design/domain/forge/keeping-up.md, 5).
use crate::domain::outage;
use alloc::boxed::Box;
use skein_forge::api;
use skein_lib::{Duration, List, Time, Wall};
use temper_engine_domain_forge_change::{Clock, Execution, Reading};
use temper_engine_domain_forge_landing as policy;

/// Dispatches with different inputs cannot share the run-matching window
/// (temper/docs/design/domain/landing-search-by-test.md, 5).
/// Restored caller-owned flights count before their first step, too.
pub(crate) fn busy(
    d: &crate::Domain,
    repository: api::Repository,
    workflow: &[u8],
    commit: api::Commit,
    inputs: &[api::Input],
) -> bool {
    blocking(d, repository, workflow, commit, inputs, None).is_some()
}

/// A tier waits for a dispatch of its exact inputs as well as an incompatible one.
pub(crate) fn blocking(
    d: &crate::Domain,
    repository: api::Repository,
    workflow: &[u8],
    commit: api::Commit,
    inputs: &[api::Input],
    tier: Option<u64>,
) -> Option<u64> {
    for (_, follow) in &d.landing.flights {
        if follow.conflicts(repository, workflow, commit, inputs, tier) {
            return Some(follow.task);
        }
    }
    for (_, follow) in &d.landing.faults {
        if follow.conflicts(repository, workflow, commit, inputs, tier) {
            return Some(follow.task);
        }
    }
    for (_, row) in &d.tiers {
        if let Some(follow) = crate::tiers::in_flight(d, row)
            && follow.conflicts(repository, workflow, commit, inputs, tier)
        {
            return Some(follow.task);
        }
    }
    for (_, row) in &d.changes {
        if let Some(follow) = crate::follow_check::in_flight(d, row)
            && follow.conflicts(repository, workflow, commit, inputs, tier)
        {
            return Some(follow.task);
        }
    }
    None
}

/// The shared LF-terminated selection encoding (domain/landing-search-by-test.md, 3).
pub(crate) fn tests_input(tests: &[Box<[u8]>]) -> api::Input {
    let mut length = 0_usize;
    for test in tests {
        length = length.checked_add(test.len()).expect("bounded ids").checked_add(1).expect("newline");
    }
    let mut value = skein_lib::Writer::new(length);
    for test in tests {
        value.put(test).expect("measured ids");
        value.put(b"\n").expect("newline per id");
    }
    api::Input { name: Box::from(b"temper_tests".as_slice()), value: value.finish() }
}

/// One caller-owned dispatch and its current run. The caller persists its follow window.
#[derive(Clone, Hash, Debug)]
#[expect(clippy::partial_pub_fields, reason = "the dispatch wall key is internal to the follower's callers")]
pub struct Follow {
    pub task: u64,
    pub entry: u64,
    pub purpose: Box<[u8]>,
    pub repository: api::Repository,
    pub workflow: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub commit: api::Commit,
    pub inputs: Box<[api::Input]>,
    pub start: Option<Time>,
    pub waiting: bool,
    pub since: Option<Time>,
    pub(crate) wall: Option<Wall>,
    pub clock: Option<Clock>,
    pub run: Option<api::Run>,
    pub outcome: Option<policy::Verdict>,
    pub writes: Box<[api::Write]>,
    pub page: u32,
    /// A gate's judgement when its run leaves the active key without a receipt.
    pub(crate) gate_problem: Option<crate::landing::GateProblem>,
}
#[derive(Clone, Debug)]
pub struct Ended {
    pub run: Option<api::Run>,
    pub outcome: policy::Verdict,
}

/// Start a workflow under the caller's task, entry and stable purpose.
#[must_use]
#[expect(clippy::too_many_arguments, reason = "the shared follower receives the caller's entire dispatch")]
pub fn follow(
    task: u64,
    entry: u64,
    purpose: Box<[u8]>,
    repository: api::Repository,
    workflow: Box<[u8]>,
    branch: Box<[u8]>,
    commit: api::Commit,
    inputs: Box<[api::Input]>,
) -> Follow {
    let write = api::Write::Dispatch { workflow: workflow.clone(), branch: branch.clone(), inputs: inputs.clone() };
    Follow {
        task,
        entry,
        purpose,
        repository,
        workflow,
        branch,
        commit,
        inputs,
        start: None,
        waiting: false,
        since: None,
        wall: None,
        clock: None,
        run: None,
        outcome: None,
        writes: Box::new([write]),
        page: 1,
        gate_problem: None,
    }
}

/// Retry each failed job of a job fault, otherwise dispatch afresh. The caller
/// supplies one outbox entry for each write, preserving its ordinary commit fence.
pub fn retry(follow: &mut Follow, attempt: u16) {
    let jobs = match follow.outcome {
        Some(policy::Verdict::Fault(
            policy::Fault::SetUp | policy::Fault::Completion | policy::Fault::NoStep | policy::Fault::Unreported,
        )) => true,
        Some(
            policy::Verdict::Running
            | policy::Verdict::Passed
            | policy::Verdict::Failed
            | policy::Verdict::Fault(
                policy::Fault::Cancelled
                | policy::Fault::OtherCommit
                | policy::Fault::Lost
                | policy::Fault::MissingWorkflow,
            ),
        )
        | None => false,
    };
    retry_run(follow, attempt, jobs);
}

/// A broken gate with a completed run can retry the failed jobs, too.
pub(crate) fn retry_run(follow: &mut Follow, attempt: u16, jobs: bool) {
    assert!(attempt > 1, "a retry follows the first attempt");
    let mut writes = List::with_capacity(match &follow.run {
        Some(run) => u32::try_from(run.jobs.len()).expect("bounded jobs").max(1),
        None => 1,
    });
    if jobs && let Some(run) = &follow.run {
        for job in &run.jobs {
            if job.conclusion == Some(api::Conclusion::Failure) {
                writes
                    .push(api::Write::Rerun {
                        attempt: api::JobAttempt {
                            head: follow.commit,
                            run: run.id,
                            job: job.id,
                            attempt: job.attempt,
                        },
                    })
                    .expect("one rerun per failed job");
            }
        }
    }
    if writes.is_empty() {
        writes
            .push(api::Write::Dispatch {
                workflow: follow.workflow.clone(),
                branch: follow.branch.clone(),
                inputs: follow.inputs.clone(),
            })
            .expect("one dispatch");
        follow.run = None;
        follow.start = None;
    }
    follow.writes = writes.into_boxed();
    follow.outcome = None;
    follow.gate_problem = None;
    follow.page = 1;
}

/// A known-flake failure reruns its failed jobs without spending a runner-fault attempt
/// (domain/landing-regate.md, 2). The caller bounds and persists the pending jobs.
pub(crate) fn rerun_flake(follow: &mut Follow) {
    let run = follow.run.as_ref().expect("a failed flake has a run");
    let mut writes = List::with_capacity(16);
    for job in &run.jobs {
        if job.conclusion == Some(api::Conclusion::Failure) {
            writes
                .push(api::Write::Rerun {
                    attempt: api::JobAttempt { head: follow.commit, run: run.id, job: job.id, attempt: job.attempt },
                })
                .expect("bounded failed jobs");
        }
    }
    follow.writes = writes.into_boxed();
    follow.outcome = None;
    follow.page = 1;
}

impl Follow {
    /// Count to `now` for a bound check, but do not check the bound during an outage.
    pub(crate) fn counting_clock(&self, d: &crate::Domain, now: Wall) -> Option<Clock> {
        let clock = self.clock?;
        let forge = self.repository.forge;
        if outage::since(d, forge).is_some() {
            return None;
        }
        Some(clock.counted(now, outage::within_wall(d, forge, clock.at, now)))
    }

    /// The gate's bound if the last reading continues, excluding forge outages.
    pub(crate) fn gate_deadline(&self, d: &crate::Domain, running: Duration, waiting: Duration) -> Option<Wall> {
        let clock = self.clock?;
        if self.outcome.is_some() {
            return None;
        }
        let remaining = if clock.ran > running || clock.waited >= waiting {
            0
        } else {
            match clock.seen {
                // The run holds strictly past its running limit.
                Execution::Running => running.as_nanos().saturating_sub(clock.ran.as_nanos()).saturating_add(1),
                Execution::Waiting => waiting.as_nanos().saturating_sub(clock.waited.as_nanos()),
                Execution::Unknown => return None,
            }
        };
        outage::wall_bound(d, self.repository.forge, clock.at, Duration::from_nanos(remaining))
    }

    fn conflicts(
        &self,
        repository: api::Repository,
        workflow: &[u8],
        commit: api::Commit,
        inputs: &[api::Input],
        tier: Option<u64>,
    ) -> bool {
        let live = match self.outcome {
            Some(policy::Verdict::Passed | policy::Verdict::Failed) => false,
            Some(policy::Verdict::Fault(_) | policy::Verdict::Running) | None => true,
        };
        live && self.repository == repository
            && self.workflow.as_ref() == workflow
            && self.commit == commit
            && match tier {
                Some(task) => self.task != task,
                None => self.inputs.as_ref() != inputs,
            }
    }

    /// Take the next committed write; the caller records the supplied entry number.
    pub fn write(&mut self, entry: u64) -> Option<api::Write> {
        let mut remaining = List::with_capacity(u32::try_from(self.writes.len()).expect("bounded jobs"));
        let mut first = None;
        for write in core::mem::replace(&mut self.writes, Box::new([])) {
            if first.is_none() {
                first = Some(write);
            } else {
                remaining.push(write).expect("remaining writes");
            }
        }
        self.writes = remaining.into_boxed();
        self.entry = entry;
        self.waiting = first.is_some();
        if first.is_some() {
            self.wall = None;
            self.clock = None;
        }
        if let Some(api::Write::Rerun { .. }) = &first
            && let Some(run) = &mut self.run
        {
            run.state = api::RunState::Running;
            run.conclusion = None;
        }
        first
    }
    #[must_use]
    pub fn read(&self) -> Option<api::Read> {
        if self.outcome.is_some() || self.start.is_none() || self.waiting {
            return None;
        }
        Some(match &self.run {
            Some(run) => api::Read::Run { run: run.id },
            None => api::Read::Runs { workflow: self.workflow.clone(), commit: self.commit, page: self.page },
        })
    }
    /// Accept a matching run only from temper's own dispatch window. A terminal
    /// observation is returned once, then kept as the caller's current verdict.
    pub fn answered(
        &mut self,
        answer: Result<api::Answer, api::Error>,
        writer: u64,
        now: Time,
        wall: Wall,
        lifetime: Duration,
        outage: Duration,
    ) -> Option<Ended> {
        if let Err(api::Error::Unavailable | api::Error::Timeout) = &answer {
            return None;
        }
        match answer {
            Ok(api::Answer::Runs { runs, more }) => {
                for run in runs {
                    if run.actor == writer
                        && run.event == api::Event::Dispatch
                        && run.commit == self.commit
                        && run.workflow == self.workflow
                        && Some(run.created) >= self.start
                    {
                        self.observe(&run, wall, outage);
                        self.run = Some(run);
                        break;
                    }
                }
                if self.run.is_none() && more {
                    self.page = self.page.checked_add(1).expect("bounded run pages");
                } else {
                    self.page = 1;
                }
            }
            Ok(api::Answer::Run(run)) => {
                if match &self.run {
                    Some(known) => known.id == run.id,
                    None => false,
                } {
                    self.observe(&run, wall, outage);
                    if !self.writes.is_empty() {
                        self.run = Some(run);
                        return None;
                    }
                    let outcome = verdict(&run, self.commit);
                    self.run = Some(run);
                    if outcome != policy::Verdict::Running && self.outcome.is_none() {
                        self.outcome = Some(outcome);
                        return Some(Ended { run: self.run.clone(), outcome });
                    }
                }
            }
            Ok(_) | Err(_) => {}
        }
        if self.run.is_none()
            && self.outcome.is_none()
            && let Some(start) = self.since.or(self.start)
            && now >= start.saturating_add(lifetime)
        {
            let outcome = policy::Verdict::Fault(policy::Fault::Lost);
            self.outcome = Some(outcome);
            return Some(Ended { run: None, outcome });
        }
        None
    }

    fn observe(&mut self, run: &api::Run, wall: Wall, outage: Duration) {
        let Some(since) = self.wall else { return };
        let execution = match run.state {
            api::RunState::Running => Execution::Running,
            api::RunState::Waiting => Execution::Waiting,
            api::RunState::Completed => return,
        };
        let mut attempt = 0;
        for job in &run.jobs {
            attempt = attempt.max(job.attempt);
        }
        let reading = Reading { execution, run: run.id, attempt };
        self.clock = Some(Clock::observe(self.clock, since, self.commit, reading, wall, outage));
    }
}

fn conclusion(value: Option<api::Conclusion>) -> Option<policy::Conclusion> {
    match value {
        Some(api::Conclusion::Success) => Some(policy::Conclusion::Success),
        Some(api::Conclusion::Failure) => Some(policy::Conclusion::Failure),
        Some(api::Conclusion::Cancelled) => Some(policy::Conclusion::Cancelled),
        Some(api::Conclusion::Skipped) => Some(policy::Conclusion::Skipped),
        None => None,
    }
}
#[must_use]
pub fn verdict(run: &api::Run, candidate: api::Commit) -> policy::Verdict {
    let mut jobs = List::with_capacity(u32::try_from(run.jobs.len()).expect("bounded jobs"));
    for job in &run.jobs {
        jobs.push(run_job(job)).expect("bounded jobs");
    }
    policy::verdict(
        &policy::Run {
            commit: run.commit,
            state: match run.state {
                api::RunState::Waiting => policy::RunState::Waiting,
                api::RunState::Running => policy::RunState::Running,
                api::RunState::Completed => policy::RunState::Completed,
            },
            conclusion: conclusion(run.conclusion),
            jobs: jobs.into_boxed(),
            cancelled_by_temper: false,
        },
        candidate,
    )
}

pub(crate) fn run_job(job: &api::RunJob) -> policy::Job {
    policy::Job {
        conclusion: conclusion(job.conclusion),
        failed: match &job.step {
            Some(step) => Some(step.number),
            None => None,
        },
        steps: job.steps,
    }
}

/// Keep the first runner fact as well as any workflow step failure.
pub(crate) fn gate_jobs(run: &api::Run) -> (bool, Option<(policy::Fault, u64)>) {
    let mut failed = false;
    let mut runner = None;
    for job in &run.jobs {
        if let Some(fault) = policy::job_fault(run_job(job), false) {
            if runner.is_none() {
                runner = Some((fault, job.id));
            }
        } else if job.conclusion == Some(api::Conclusion::Failure) {
            failed = true;
        }
    }
    (failed, runner)
}

impl Follow {
    pub(crate) fn restore(&mut self, flight: &crate::TierFlight, actor: u64) {
        self.clock = flight.clock;
        self.wall = match flight.clock {
            Some(clock) => Some(clock.since),
            None => None,
        };
        self.entry = flight.entry;
        self.start = flight.start;
        self.since = flight.since;
        self.waiting = flight.waiting;
        if let Some(id) = flight.run {
            self.run = Some(api::Run {
                id,
                number: 0,
                workflow: self.workflow.clone(),
                commit: self.commit,
                event: api::Event::Dispatch,
                actor,
                state: api::RunState::Running,
                conclusion: None,
                url: Box::new([]),
                created: flight.start.unwrap_or(Time::ZERO),
                jobs: Box::new([]),
            });
        }
        self.writes = Box::new([]);
        let mut writes = List::with_capacity(u32::try_from(flight.pending.len()).expect("pending jobs"));
        for attempt in &flight.pending {
            writes.push(api::Write::Rerun { attempt: *attempt }).expect("pending jobs");
        }
        self.writes = writes.into_boxed();
        // An empty, unsent flight is a fresh dispatch; a sent one is followed.
        if flight.start.is_none() && !flight.waiting && flight.pending.is_empty() && flight.fault.is_none() {
            self.writes = Box::new([api::Write::Dispatch {
                workflow: self.workflow.clone(),
                branch: self.branch.clone(),
                inputs: self.inputs.clone(),
            }]);
        }
        if let Some(report) = &flight.report {
            let run = self.run.as_mut().expect("failed workflow identity");
            run.number = report.number;
            run.url.clone_from(&report.url);
            run.state = api::RunState::Completed;
            run.conclusion = Some(api::Conclusion::Failure);
            self.outcome = Some(policy::Verdict::Failed);
        }
        if let Some(fault) = flight.fault {
            self.outcome = Some(policy::Verdict::Fault(fault));
        }
    }
    pub(crate) fn progress(&self, next: Option<Time>) -> crate::TierFlight {
        let mut pending = List::with_capacity(u32::try_from(self.writes.len()).expect("pending writes"));
        for write in &self.writes {
            if let api::Write::Rerun { attempt } = write {
                pending.push(*attempt).expect("pending jobs");
            }
        }
        crate::TierFlight {
            clock: self.clock,
            entry: self.entry,
            start: self.start,
            since: self.since,
            waiting: self.waiting,
            next,
            run: match &self.run {
                Some(run) => Some(run.id),
                None => None,
            },
            pending: pending.into_boxed(),
            report: match self.outcome {
                Some(policy::Verdict::Failed) => {
                    let run = self.run.as_ref().expect("failed workflow");
                    Some(crate::ReceiptRun { id: run.id, number: run.number, url: run.url.clone() })
                }
                Some(policy::Verdict::Fault(_) | policy::Verdict::Passed | policy::Verdict::Running) | None => None,
            },
            fault: match self.outcome {
                Some(policy::Verdict::Fault(fault)) => Some(fault),
                Some(policy::Verdict::Failed | policy::Verdict::Passed | policy::Verdict::Running) | None => None,
            },
        }
    }
}
