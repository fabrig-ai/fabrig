//! A gathering's concluding word, delegate gate and reach (jig/docs/design/domain/tasks/gatherings.md, 2–6).
use crate::domain::{Domain, publish, record, refused, task_mut};
use crate::{
    Closing, Contract, EndedBy, Ending, Executor, Limits, New, Party, Phase, Refusal, Request, Stage, TaskResult,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, Queue, ReplyTo, Wall, Writer};

/// The first party to conclude a gathering and the decision's wall time (gatherings.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Concluded {
    pub by: u64,
    pub at: Wall,
}

/// Whether this executor is a gathering (domain/tasks/gatherings.md, 2).
#[must_use]
pub fn executor(executor: Executor) -> bool {
    match executor {
        Executor::Procedure { connector, code } => connector == u16::MAX && code == 2,
        Executor::Agent { .. } | Executor::Person(_) | Executor::Job { .. } => false,
    }
}

/// The live gathering that requested this live task, if any.
pub(crate) fn requester(domain: &Domain, delegate: u64) -> Option<&crate::TaskRecord> {
    let delegate = record(domain, delegate)?;
    match delegate.requester {
        Party::Task(parent) => {
            let row = record(domain, parent)?;
            if executor(row.executor()) { Some(row) } else { None }
        }
        Party::Person(_) | Party::Deployment { .. } => None,
    }
}

/// The delegation link through one gathering, not an introduced reference.
pub(crate) fn reaches(domain: &Domain, source: u64, target: u64) -> bool {
    match requester(domain, target) {
        Some(row) => row.requester == Party::Task(source),
        None => false,
    }
}

pub(crate) fn shape(new: &New) -> bool {
    !new.spec.asks
        && new.spec.parameters.is_empty()
        && new.dependencies.is_empty()
        && match new.contract {
            Contract::Report { .. } => true,
            Contract::Verdict { .. } | Contract::Change { .. } | Contract::Approval { .. } | Contract::Job { .. } => {
                false
            }
        }
}

pub(crate) fn conclude(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: u64,
    number: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return refused(to, Some(number), Refusal::NotReady, out);
    }
    let Some(row) = record(domain, number) else { return refused(to, Some(number), Refusal::Unknown, out) };
    if !executor(row.executor()) || by == 0 {
        return refused(to, Some(number), Refusal::Contract, out);
    }
    if row.concluded().is_none() {
        if row.revision == u64::MAX {
            return refused(to, Some(number), Refusal::State, out);
        }
        let row = &mut task_mut(domain, number).expect("live gathering").record;
        row.procedure_mut().expect("a gathering is a procedure").concluded = Some(Concluded { by, at: env.wall });
        crate::control::history(domain, number, env.wall, Party::Person(by), crate::Change::Concluded, &[], out);
        publish(domain, env, number, out);
    }
    settle(domain, env, number, out);
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn ready(row: &crate::TaskRecord) -> bool {
    row.concluded().is_some()
        && row.delegates.is_empty()
        && match row.phase {
            Phase::Active(_) => true,
            Phase::Waiting | Phase::Held { .. } | Phase::Closing(_) | Phase::Ended(_) => false,
        }
}

pub(crate) fn settle(domain: &mut Domain, env: &Env<Limits>, number: u64, out: &mut Queue<Request>) {
    let Some(row) = record(domain, number) else { return };
    if !executor(row.executor()) || !ready(row) {
        return;
    }
    match row.flags.ended_by {
        EndedBy::Closer(_) => return crate::closer::ask(domain, number, out),
        EndedBy::Requester => {}
        EndedBy::Result | EndedBy::Standing => return,
    }
    let done = Decimal::of(u64::from(row.ended_delegates.done));
    let failed = Decimal::of(u64::from(row.ended_delegates.failed));
    let cancelled = Decimal::of(u64::from(row.ended_delegates.cancelled));
    let parts = [
        b"Concluded: ".as_slice(),
        done.as_bytes(),
        b" done, ",
        failed.as_bytes(),
        b" failed, ",
        cancelled.as_bytes(),
        b" cancelled.",
    ];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("three bounded decimal counts");
    }
    let mut words = Writer::new(length);
    for part in parts {
        words.put(part).expect("measured report words");
    }
    let result = TaskResult::Report { raised: Box::new([]), words: words.finish() };
    task_mut(domain, number).expect("live gathering").record.phase =
        Phase::Closing(Closing { stage: Stage::Delegates, ending: Ending::Done(result) });
    publish(domain, env, number, out);
}
