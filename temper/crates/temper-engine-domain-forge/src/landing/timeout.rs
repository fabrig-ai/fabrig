//! The fresh reads before a gate's timeout hold (temper/docs/design/domain/landing-proof.md, 2.1).
use super::{
    Domain, Env, Limits, Pending, ReadStep, Request, Stage, api, ask, collect, pending_for, read_ready, read_wait,
};
use crate::{ReceiptKey, domain::outage};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::waits::{AtBound, Reported, ReportedBound, Thing, WaitKind, WaitObject};
use skein_lib::{Duration, List, Queue, Token, Wall};
use temper_client_protocol_wire::waits::{LANDING_READ, LANDING_READ_JOB, LANDING_READ_RUN, THING_RUN};

#[derive(Hash, Debug)]
pub(super) struct Check {
    key: ReceiptKey,
    entry: u64,
    number: u64,
    since: Wall,
    figure: Duration,
    resume: Option<Resume>,
    run: Option<api::Run>,
}

#[derive(Hash, Debug)]
struct Resume {
    stage: Stage,
    repository: api::Repository,
    read: api::Read,
}

pub(super) struct Target {
    key: ReceiptKey,
    entry: u64,
    run: u64,
    number: u64,
    at: Wall,
}

pub(super) fn target(d: &Domain, task: u64, wall: Wall) -> Option<Target> {
    let at = read_wait::gate_wake(d, task)?;
    if at > wall {
        return None;
    }
    let row = d.landing.rows.get(&task)?;
    let Some(super::policy::Awaited::Run { member, gate }) = row.waiting else { return None };
    let key = read_wait::gate_key(d, row, member, gate)?;
    let flight = d.landing.flights.get(&key)?;
    for_flight(key, flight, at)
}

pub(super) fn for_flight(key: ReceiptKey, flight: &crate::runs::Follow, at: Wall) -> Option<Target> {
    let run = flight.run.as_ref()?;
    Some(Target { key, entry: flight.entry, run: run.id, number: run.number, at })
}

pub(super) fn start(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    target: Target,
    out: &mut Queue<Request>,
) {
    let stage = core::mem::replace(&mut p.stage, Stage::StallRun);
    let resume = Resume { stage, repository: p.repository, read: p.read.clone() };
    let repository = target.key.repository;
    p.timeout = Some(Box::new(Check {
        key: target.key,
        entry: target.entry,
        number: target.number,
        since: target.at,
        figure: env.limits.change_policy.stall,
        resume: Some(resume),
        run: None,
    }));
    p.stall = None;
    d.landing.due.remove(&p.task);
    ask(d, env, owner, p, repository, api::Read::Run { run: target.run }, out);
}

pub(super) fn answered(
    d: &mut Domain,
    env: &Env<Limits>,
    owner: Token,
    mut p: Pending,
    answer: Result<api::Answer, api::Error>,
    out: &mut Queue<Request>,
) {
    let check = p.timeout.as_mut().expect("timeout check");
    if let Stage::StallRun = p.stage {
        let Ok(api::Answer::Run(run)) = answer else {
            d.landing.pending.insert(owner, p).expect("confirmation keeps its slot");
            super::wait_in_line(d, owner, env.now, out);
            return;
        };
        if run.state != api::RunState::Completed {
            p.stall = Some(crate::stall::Report::run(&run));
        }
        check.run = Some(run);
    } else {
        p.stall.as_mut().expect("job details follow the run").answered(answer);
    }
    if let Some(stall) = &mut p.stall
        && let Some(read) = stall.next()
    {
        p.stage = Stage::StallJobs;
        let repository = check.key.repository;
        ask(d, env, owner, p, repository, read, out);
        return;
    }
    let resume = check.resume.take().expect("resume the interrupted step");
    if let Stage::Collect = resume.stage {
        p.stage = Stage::Collect;
        collect(d, env, owner, p, out);
    } else if let Stage::Run { ref key, .. } = resume.stage
        && *key == check.key
    {
        let key = key.clone();
        read_confirmed(d, owner, p, key);
    } else {
        p.stage = resume.stage;
        ask(d, env, owner, p, resume.repository, resume.read, out);
    }
}

pub(super) fn confirmed(p: &Pending, key: &ReceiptKey, entry: u64) -> bool {
    if let Some(check) = &p.timeout {
        check.key == *key && check.entry == entry && check.resume.is_none() && p.stall.is_some()
    } else {
        false
    }
}

pub(super) fn has_run(p: &Pending, key: &ReceiptKey, entry: u64) -> bool {
    if let Some(check) = &p.timeout { check.key == *key && check.entry == entry && check.run.is_some() } else { false }
}

pub(super) fn read_confirmed(d: &mut Domain, owner: Token, mut p: Pending, key: ReceiptKey) {
    let check = p.timeout.as_ref().expect("confirmation for the run");
    p.stage = Stage::Run { key, pages: 1 };
    p.flight_entry = Some(check.entry);
    p.resource = None;
    p.cached = true;
    d.landing.pending.insert(owner, p).expect("confirmation keeps its slot");
}

pub(super) fn confirmed_run(p: &Pending) -> Option<api::Run> {
    if let Stage::Run { .. } = p.stage
        && p.resource.is_none()
    {
        return p.timeout.as_ref()?.run.clone();
    }
    None
}

pub(super) fn consume_run(p: &mut Pending) {
    if let Stage::Run { .. } = p.stage
        && p.resource.is_none()
        && let Some(check) = &mut p.timeout
    {
        check.run = None;
    }
}

fn bound(d: &Domain, check: &Check) -> Option<Wall> {
    outage::wall_bound(d, check.key.repository.forge, check.since, check.figure)
}

fn deadline(d: &Domain, p: &Pending) -> Option<Wall> {
    if p.entry == 0 || p.heard.cancelled || !read_wait::active(d, d.landing.rows.get(&p.task)?) {
        return None;
    }
    match &p.timeout {
        Some(check) => bound(d, check),
        None => Some(target(d, p.task, Wall::from_nanos(u64::MAX))?.at),
    }
}

pub(super) fn next_deadline(d: &Domain) -> Option<Wall> {
    let mut next: Option<Wall> = None;
    for (_, p) in &d.landing.pending {
        if let Some(at) = deadline(d, p) {
            next = Some(match next {
                Some(prior) => prior.min(at),
                None => at,
            });
        }
    }
    next
}

pub(super) fn fire(d: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    let mut due = List::with_capacity(d.landing.pending.len());
    for (owner, pending) in &d.landing.pending {
        if let Some(at) = deadline(d, pending)
            && at <= env.wall
        {
            due.push(*owner).expect("one confirmation clock per landing");
        }
    }
    for owner in due.into_boxed() {
        let Some(p) = d.landing.pending.remove(&owner) else { continue };
        d.read_line.leave(super::Waiter::Landing(owner));
        outage::forget_read(d, owner);
        if let Some(check) = &p.timeout {
            let row = d.landing.rows.get(&p.task).expect("confirmation's landing");
            let failure = read_wait::Failure::pending(row, &p, read_wait::Cause::Pending);
            read_ready(d, p.task, ReadStep::ConfirmationExpired { run: check.number, failure }, out);
        } else if let Some(target) = target(d, p.task, env.wall) {
            // The previous owner's answer belongs to the interrupted read.
            d.sequence = d.sequence.checked_add(1).expect("read sequence");
            let owner = Token::new(d.sequence | (1_u64 << 62));
            start(d, env, owner, p, target, out);
        }
    }
}

pub(crate) fn report(d: &Domain, task: u64) -> Option<Reported> {
    let p = d.landing.pending.get(&pending_for(d, task)?)?;
    let check = p.timeout.as_ref()?;
    let step = if let Stage::StallRun = p.stage {
        LANDING_READ_RUN
    } else if let Stage::StallJobs = p.stage {
        LANDING_READ_JOB
    } else {
        LANDING_READ
    };
    let forge = check.key.repository.forge;
    if let Some(behind) = outage::behind(d, forge, step, check.since) {
        return Some(behind);
    }
    let at = bound(d, check)?;
    let things = List::from_boxed(Box::new([Thing { what: THING_RUN, number: check.number, owner: None }]));
    Some(Reported {
        kind: WaitKind::Step,
        object: WaitObject::Procedure { step, things },
        since: check.since,
        bound: ReportedBound::At { at, then: AtBound::Hold },
    })
}
