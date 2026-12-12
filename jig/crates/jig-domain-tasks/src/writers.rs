//! Durable, exclusive writer slots for held resources (domain/tasks/holds.md, 3).
//! The hub knows only opaque names and fences; connectors own fresh reads.
use crate::domain::{Domain, record, refused};
use crate::{Limits, Name, Party, Refusal, Request, Stored, Writer, WriterSlot};
use skein_lib::{Env, Queue, ReplyTo};

#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct LiveWriter {
    pub(crate) saved: WriterSlot,
    // A restored effect's durable slot carries the entry but not the task.
    effect_task: Option<u64>,
}

impl LiveWriter {
    fn task(&self) -> Option<u64> {
        match self.saved.writer {
            Writer::Run { task, .. } => Some(task),
            Writer::Effect { .. } => self.effect_task,
        }
    }
}

fn covers(domain: &Domain, task: u64, holder: Option<u64>, limit: u32) -> bool {
    let Some(holder) = holder else { return false };
    below(domain, task, holder, limit)
}

fn below(domain: &Domain, task: u64, ancestor: u64, limit: u32) -> bool {
    let mut current = Some(task);
    for _ in 0..limit {
        let Some(at) = current else { break };
        if at == ancestor {
            return true;
        }
        current = match record(domain, at) {
            Some(row) => match row.requester {
                Party::Task(parent) => Some(parent),
                Party::Person(_) | Party::Deployment { .. } => None,
            },
            None => None,
        };
    }
    false
}

fn room(domain: &Domain, count: u32) -> bool {
    match domain.writers.len().checked_add(count) {
        Some(used) => used <= domain.writers.capacity(),
        None => false,
    }
}

fn take(domain: &mut Domain, task: u64, resource: Name, writer: Writer, out: &mut Queue<Request>) {
    let current = domain.writers.get(&resource);
    assert!(current.is_none(), "take writer slot for {resource:?}: {writer:?} needs a vacant slot, found {current:?}");
    let Some(number) = domain.next_writer.checked_add(1) else {
        unreachable!("take writer slot for {resource:?}: next slot number must fit for {writer:?}");
    };
    let slot = WriterSlot { number, resource: resource.clone(), writer, lost: false };
    let effect_task = match writer {
        Writer::Effect { .. } => Some(task),
        Writer::Run { .. } => None,
    };
    let inserted = domain.writers.insert(resource, LiveWriter { saved: slot.clone(), effect_task });
    assert!(inserted == Ok(None), "take writer slot for {:?}: {writer:?} must have admitted room", slot.resource);
    domain.next_writer = number;
    out.push(Request::WriterTaken { task, resource: slot.resource.clone(), writer });
    out.push(Request::Save { record: Stored::Writer(slot) });
}

fn held<'a>(domain: &'a mut Domain, resource: &Name, writer: Writer) -> &'a mut LiveWriter {
    let Some(slot) = domain.writers.get_mut(resource) else {
        unreachable!("writer slot for {resource:?}: expected {writer:?}, found vacant");
    };
    assert!(
        slot.saved.writer == writer,
        "writer slot for {resource:?}: expected {writer:?}, found {:?}",
        slot.saved.writer
    );
    slot
}

fn free(
    domain: &mut Domain,
    env: &Env<Limits>,
    resource: &Name,
    writer: Writer,
    effect_task: Option<u64>,
    out: &mut Queue<Request>,
) {
    let live = held(domain, resource, writer);
    let number = live.saved.number;
    let task = live.task().or(effect_task);
    domain.writers.remove(resource);
    out.push(Request::Erase { key: crate::Key::Writer(number) });
    out.push(Request::WriterFreed { task, resource: resource.clone(), writer });
    // A hold handed downward can wait for its ancestor's run writer.
    // Ordinary delegate results and effect settlements have their own wake
    // routes, after the connector has received their outcome.
    if let Some(holder) = crate::holds::writer_holder(domain, resource) {
        match writer {
            Writer::Run { task, .. } => {
                if holder != task && below(domain, holder, task, env.limits.depth.saturating_add(1)) {
                    crate::domain::wake_procedure(domain, env, holder, out);
                }
            }
            Writer::Effect { .. } => {}
        }
    }
}

/// Why a run could not take its writer slots.
#[derive(PartialEq, Eq, Debug)]
pub enum ClaimRefusal {
    Invalid(InvalidWrites),
    Waiting(Name),
    Full(crate::Capacity),
}

#[derive(PartialEq, Eq, Debug)]
pub enum InvalidWrites {
    TooMany,
    NoTask,
    Resource { resource: Name, holder: Option<u64>, cause: InvalidWrite },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InvalidWrite {
    Name,
    Access,
    Holder,
    Duplicate,
}

impl Domain {
    /// Check the entire set without taking any slots. A wait or full room
    /// is returned only when all of the writes are valid for the task.
    pub fn check_run_writers(
        &self,
        limits: &Limits,
        task: u64,
        attempt: u64,
        writes: &[Name],
    ) -> Result<(), ClaimRefusal> {
        claim_admission(self, limits, task, attempt, writes)
    }
}

fn claim_admission(
    domain: &Domain,
    limits: &Limits,
    task: u64,
    attempt: u64,
    writes: &[Name],
) -> Result<(), ClaimRefusal> {
    let Ok(count) = u32::try_from(writes.len()) else { return Err(ClaimRefusal::Invalid(InvalidWrites::TooMany)) };
    if count > limits.holdings {
        return Err(ClaimRefusal::Invalid(InvalidWrites::TooMany));
    }
    let Some(row) = record(domain, task) else { return Err(ClaimRefusal::Invalid(InvalidWrites::NoTask)) };
    let mut waiting = None;
    for (index, resource) in writes.iter().enumerate() {
        let holder = crate::holds::writer_holder(domain, resource);
        let cause = if !crate::holds::valid_name(limits, resource) {
            Some(InvalidWrite::Name)
        } else if crate::holds::available_access(domain, row.project, resource) != crate::ResourceAccess::Writable {
            Some(InvalidWrite::Access)
        } else if !covers(domain, task, holder, limits.depth.saturating_add(1)) {
            Some(InvalidWrite::Holder)
        } else if writes.get(..index).expect("index from writes").contains(resource) {
            Some(InvalidWrite::Duplicate)
        } else {
            None
        };
        if let Some(cause) = cause {
            return Err(ClaimRefusal::Invalid(InvalidWrites::Resource { resource: resource.clone(), holder, cause }));
        }
        if waiting.is_none() && domain.writers.contains_key(resource) {
            waiting = Some(resource);
        }
    }
    if let Some(resource) = waiting {
        return Err(ClaimRefusal::Waiting(resource.clone()));
    }
    if !room(domain, count) {
        return Err(ClaimRefusal::Full(crate::Capacity {
            project: Some(row.project),
            by: Party::Task(task),
            action: crate::CapacityAction::Claim { attempt },
            cause: crate::CapacityCause::Writers { limit: domain.writers.capacity() },
        }));
    }
    Ok(())
}

pub(crate) fn claim(
    domain: &mut Domain,
    limits: &Limits,
    task: u64,
    attempt: u64,
    writes: &[Name],
    out: &mut Queue<Request>,
) -> Result<(), ClaimRefusal> {
    claim_admission(domain, limits, task, attempt, writes)?;
    let owner = Writer::Run { task, attempt };
    for resource in writes {
        take(domain, task, resource.clone(), owner, out);
    }
    Ok(())
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    lost: bool,
    out: &mut Queue<Request>,
) {
    let writer = Writer::Run { task, attempt };
    let mut resources = skein_lib::List::with_capacity(domain.writers.capacity());
    // Runs that wrote nothing have no slots to mark or free.
    for (resource, slot) in &domain.writers {
        if slot.saved.writer == writer {
            let added = resources.push(resource.clone());
            assert!(added.is_ok(), "collect writer slot for {resource:?}: {writer:?} must fit in the slot list");
        }
    }
    for resource in &resources {
        if lost {
            let slot = held(domain, resource, writer);
            slot.saved.lost = true;
            out.push(Request::Save { record: Stored::Writer(slot.saved.clone()) });
        } else {
            free(domain, env, resource, writer, None, out);
        }
    }
}

pub(crate) fn read_afresh(domain: &mut Domain, env: &Env<Limits>, resource: &Name, out: &mut Queue<Request>) {
    let Some(WriterSlot { writer: writer @ Writer::Run { .. }, lost: true, .. }) = domain.writer(resource) else {
        return;
    };
    free(domain, env, resource, *writer, None, out);
}

/// Keep a run writer's task and hold owner until its answer or lost-attempt fresh read.
pub(crate) fn closing_blocked(domain: &Domain, task: u64) -> bool {
    for (resource, slot) in &domain.writers {
        match slot.saved.writer {
            Writer::Run { task: owner, .. } => {
                if owner == task || crate::holds::writer_holder(domain, resource) == Some(task) {
                    return true;
                }
            }
            Writer::Effect { .. } => {}
        }
    }
    false
}

enum EffectAdmission {
    Take,
    AlreadyHeld,
    Invalid,
    Busy,
    Full,
}

fn effect_admission(
    domain: &Domain,
    limits: &Limits,
    task: u64,
    resource: &Name,
    entry: Option<u64>,
) -> EffectAdmission {
    if !crate::holds::valid_name(limits, resource)
        || !covers(domain, task, crate::holds::writer_holder(domain, resource), limits.depth.saturating_add(1))
        || entry == Some(0)
    {
        return EffectAdmission::Invalid;
    }
    if let Some(slot) = domain.writers.get(resource) {
        return match slot.saved.writer {
            Writer::Effect { entry: current } if entry == Some(current) => EffectAdmission::AlreadyHeld,
            Writer::Effect { .. } | Writer::Run { .. } => EffectAdmission::Busy,
        };
    }
    if room(domain, 1) { EffectAdmission::Take } else { EffectAdmission::Full }
}

/// Pure whole-set preflight; a repeated procedure entry keeps its own slot.
pub(crate) fn effect_ready(domain: &Domain, limits: &Limits, task: u64, resource: &Name, entry: Option<u64>) -> bool {
    match effect_admission(domain, limits, task, resource, entry) {
        EffectAdmission::Take | EffectAdmission::AlreadyHeld => true,
        EffectAdmission::Invalid | EffectAdmission::Busy | EffectAdmission::Full => false,
    }
}

pub(crate) fn effect_in_flight(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    task: u64,
    resource: Name,
    entry: u64,
    out: &mut Queue<Request>,
) {
    match effect_admission(domain, &env.limits, task, &resource, Some(entry)) {
        EffectAdmission::Take => {
            take(domain, task, resource, Writer::Effect { entry }, out);
            out.push(Request::Done { reply_to: to });
        }
        EffectAdmission::AlreadyHeld => out.push(Request::Done { reply_to: to }),
        EffectAdmission::Invalid => refused(to, Some(task), Refusal::Holds, out),
        EffectAdmission::Busy => refused(to, Some(task), Refusal::HoldTaken, out),
        EffectAdmission::Full => {
            let Some(row) = record(domain, task) else {
                unreachable!("effect {entry} on {resource:?}: the covered task {task} must be live");
            };
            let project = row.project;
            crate::capacity::refuse(
                domain,
                env,
                to,
                Some(task),
                Refusal::Holds,
                crate::Capacity {
                    project: Some(project),
                    by: Party::Task(task),
                    action: crate::CapacityAction::Effect { entry },
                    cause: crate::CapacityCause::Writers { limit: domain.writers.capacity() },
                },
                out,
            );
        }
    }
}

pub(crate) fn effect_settled(
    domain: &mut Domain,
    env: &Env<Limits>,
    resource: &Name,
    entry: u64,
    task: Option<u64>,
    out: &mut Queue<Request>,
) {
    let writer = Writer::Effect { entry };
    // This entry may have no slot here, including after an earlier settlement.
    if let Some(slot) = domain.writers.get(resource)
        && slot.saved.writer == writer
    {
        free(domain, env, resource, writer, task, out);
    }
}

pub(crate) fn restore(domain: &mut Domain, limits: &Limits, slot: WriterSlot) -> Result<(), crate::RestoreCause> {
    assert!(!domain.writers.contains_key(&slot.resource), "restore Writer({}): duplicate resource index", slot.number);
    crate::stored::fit::name(&slot.resource, limits)?;
    crate::stored::fit::room(crate::RestoreBound::Writers, domain.writers.len(), domain.writers.capacity())?;
    domain.next_writer = domain.next_writer.max(slot.number);
    let resource = slot.resource.clone();
    let live = LiveWriter { saved: slot, effect_task: None };
    assert!(domain.writers.insert(resource, live) == Ok(None), "restored writer admitted");
    Ok(())
}

pub(crate) fn link(domain: &Domain) -> Result<(), crate::RestoreFailure> {
    for (_, slot) in &domain.writers {
        let slot = &slot.saved;
        let key = crate::Key::Writer(slot.number);
        match slot.writer {
            Writer::Run { task, .. } => {
                if record(domain, task).is_none() {
                    return Err(crate::RestoreFailure {
                        key,
                        cause: crate::RestoreCause::Link { target: crate::Key::Live(task) },
                    });
                }
            }
            Writer::Effect { .. } => {}
        }
        if crate::holds::writer_holder(domain, &slot.resource).is_none() {
            return Err(crate::RestoreFailure {
                key,
                cause: crate::RestoreCause::Holder { resource: slot.resource.clone() },
            });
        }
    }
    Ok(())
}
