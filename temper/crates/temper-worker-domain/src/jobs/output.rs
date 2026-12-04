//! Job records and the handoffs they precede (temper/docs/design/domain/worker/output.md, 4–5).
use alloc::boxed::Box;
use jig_domain_host as host;
use skein_lib::{Env, List, Time, Token};

use crate::{Domain, Limits, ProcessOutput, route, tooling};

#[derive(Debug)]
pub(super) struct Job {
    records: tooling::JobOutput,
    owner: Option<Token>,
    after: Option<After>,
}

#[derive(Debug)]
enum After {
    Prepared { workspace: Token },
    Unprepared { failure: host::Preparation, detail: Box<[u8]> },
    Gone { detail: Box<[u8]> },
}

impl Job {
    pub(super) fn new(bounds: tooling::OutputBounds) -> Self {
        Self { records: tooling::JobOutput::new(bounds), owner: None, after: None }
    }

    pub(super) const fn owner(&self) -> Option<Token> {
        self.owner
    }

    fn deadline(&self) -> Option<Time> {
        // OutputTaken, not the timer, will wake us if a record holds the credit.
        if self.records.awaiting_take() { None } else { self.records.deadline() }
    }
}

fn spec(domain: &Domain, owner: Token) -> Option<(Token, Token)> {
    let entry = domain.host.hosting(owner)?;
    Some((entry.run, entry.attempt))
}

fn job(domain: &mut Domain, owner: Token) -> Option<&mut Job> {
    let identity = spec(domain, owner)?;
    Some(&mut domain.job_specs.get_mut(&identity)?.output)
}

pub(crate) fn process(domain: &mut Domain, env: &Env<Limits>, owner: Token, event: ProcessOutput) {
    if !domain.preparing.contains_key(&owner) && !domain.jobs.contains_key(&owner) {
        return;
    }
    let Some(job) = job(domain, owner) else { return };
    job.owner = Some(owner);
    match event {
        ProcessOutput::Began { label, wall } => {
            job.records.begin(&label, wall);
        }
        ProcessOutput::Read { pipe, bytes, at } => job.records.read(pipe, &bytes, at),
        ProcessOutput::Ended { ending, wall } => job.records.end(ending, wall),
        ProcessOutput::EndUnobserved => job.records.end_unobserved(),
    }
    tell(domain, env, owner);
}

pub(crate) fn taken(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    if let Some(job) = job(domain, owner) {
        job.records.taken();
        tell(domain, env, owner);
    }
}

pub(crate) fn deadline(domain: &Domain) -> Option<Time> {
    let mut next = None;
    for (_, spec) in &domain.job_specs {
        next = skein_lib::earliest(next, spec.output.deadline());
    }
    next
}

pub(crate) fn due(domain: &Domain, now: Time) -> bool {
    passed(deadline(domain), now)
}

fn passed(at: Option<Time>, now: Time) -> bool {
    match at {
        Some(at) => at <= now,
        None => false,
    }
}

pub(crate) fn fire(domain: &mut Domain, env: &Env<Limits>) {
    if !due(domain, env.now) {
        return;
    }
    let mut owners = List::with_capacity(domain.job_specs.len());
    for (_, spec) in &domain.job_specs {
        if passed(spec.output.deadline(), env.now) {
            owners.push(spec.output.owner.expect("a flush belongs to a process")).expect("one flush per job");
        }
    }
    for owner in &owners {
        tell(domain, env, *owner);
    }
}

pub(crate) fn prepare_waiting(domain: &Domain, owner: Token) -> bool {
    let Some(identity) = spec(domain, owner) else { return false };
    let Some(spec) = domain.job_specs.get(&identity) else { return false };
    match &spec.output.after {
        Some(After::Prepared { .. } | After::Unprepared { .. }) => true,
        Some(After::Gone { .. }) | None => false,
    }
}

pub(crate) fn prepared(domain: &mut Domain, env: &Env<Limits>, owner: Token, event: host::Event) {
    if let Some(job) = job(domain, owner)
        && !job.records.told_all()
    {
        let after = if let host::Event::Prepared { workspace, .. } = event {
            After::Prepared { workspace }
        } else if let host::Event::Unprepared { failure, detail, .. } = event {
            After::Unprepared { failure, detail }
        } else {
            unreachable!("preparation has a prepared or unprepared terminal")
        };
        assert!(job.after.replace(after).is_none(), "preparation settles once");
    } else {
        route::host_step(domain, env, event);
    }
}

pub(super) fn gone(domain: &mut Domain, env: &Env<Limits>, owner: Token, detail: Box<[u8]>) {
    if let Some(job) = job(domain, owner)
        && !job.records.told_all()
    {
        assert!(job.after.replace(After::Gone { detail }).is_none(), "the job goes once");
    } else {
        report(domain, env, owner, After::Gone { detail });
    }
}

fn tell(domain: &mut Domain, env: &Env<Limits>, owner: Token) {
    let Some(job) = job(domain, owner) else { return };
    let record = job.records.tell(env.now);
    let after = if job.records.told_all() { job.after.take() } else { None };
    if let Some((process, at, part)) = record {
        route::host_step(domain, env, host::Event::Job(host::FromJob::Output { owner, process, at, part }));
    }
    if let Some(after) = after {
        report(domain, env, owner, after);
    }
}

fn report(domain: &mut Domain, env: &Env<Limits>, owner: Token, after: After) {
    let event = match after {
        After::Prepared { workspace } => host::Event::Prepared { owner, workspace },
        After::Unprepared { failure, detail } => host::Event::Unprepared { owner, failure, detail },
        After::Gone { detail } => {
            domain.jobs.remove(&owner);
            host::Event::Job(host::FromJob::Gone { owner, detail })
        }
    };
    route::host_step(domain, env, event);
}
