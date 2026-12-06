//! Tasks with scripted executors and an atomic durable parent at the retained
//! production boundary (domain/tasks/README.md, 6; domain/engine/executors.md).
use jig_domain_tasks::{
    Contract, Event, Executor, Limits, New, Party, PersonAddress, ProcedureDecision, REPORT_FLOOR, Refusal,
};
use skein_lib::ReplyTo;

pub mod accounting_referee;
pub mod coverage;
pub mod referee;
pub mod stories;
pub mod trace;
pub mod work_lineage;
mod world;
pub use world::{
    Frozen, LIMITS, RETRY, Reply, World, authority, catalogue, charters, domain, efforts, run_story, run_story_choices,
    run_story_facts, run_story_traced, task,
};

/// The tasks world's project and first task.
pub const PROJECT: u32 = 1;
pub const TASK: u64 = 1;

/// The tasks world's person and their party.
pub const PERSON: u64 = 9;
pub const PERSON_PARTY: Party = Party::Person(PERSON);

/// An owner task and its member.
pub const OWNER: u64 = 1;
pub const MEMBER: u64 = 2;

/// The small tasks world with enough result room to admit a person report.
pub const PERSON_REPORT_LIMITS: Limits = Limits {
    result_bytes: REPORT_FLOOR,
    // The existing inbox allowance with three larger delegate-result reservations.
    inbox_bytes: LIMITS.inbox_bytes + 3 * PERSON_REPORT_EXTRA,
    ..LIMITS
};

/// The extra inbox bytes reserved per delegate in the person-report world.
pub const PERSON_REPORT_EXTRA: u32 = REPORT_FLOOR - LIMITS.result_bytes;

/// A task of the requested executor, with report room for a person's choice.
#[must_use]
pub fn task_for(number: u64, dependencies: &[u64], executor: Executor) -> New {
    match executor {
        Executor::Person(address) => person_report(number, dependencies, address),
        _ => New { executor, ..task(number, dependencies) },
    }
}

/// A person task whose report can hold a client's choice.
#[must_use]
pub fn person_report(number: u64, dependencies: &[u64], address: PersonAddress) -> New {
    let mut new = task(number, dependencies);
    new.executor = Executor::Person(address);
    new.contract = Contract::Report { words: REPORT_FLOOR };
    new
}

/// Send a request and read its terminal reply (jig/docs/design/domain/tasks/changes.md).
pub fn response(world: &mut World, event: impl FnOnce(ReplyTo) -> Event) -> Reply {
    let to = world.to();
    let call = to.into_token();
    world.send(event(ReplyTo::new(call)));
    world.replies[&call.raw()].clone()
}

/// Finish an agent task and settle its effects (jig/docs/design/domain/tasks/lifecycle.md, 1).
pub fn done(world: &mut World, number: u64) {
    world.claim_fresh(number);
    world.finish(number);
    world.settle(number);
}

/// Check the task, cause and dependencies of a refusal (jig/docs/design/domain/tasks/changes.md).
pub fn refused(reply: Reply, task: u64, why: Refusal, blocked: &[u64]) {
    let Reply::Refused(problem) = reply else { panic!("expected refusal, got {reply:?}") };
    assert_eq!(problem.task, Some(task));
    assert_eq!(problem.why, why);
    assert_eq!(problem.blocked_by.as_deref(), Some(blocked));
}

/// Step a procedure with its current inbox (jig/docs/design/domain/tasks/lifecycle.md, 3).
pub fn step(world: &mut World, task: u64, decision: ProcedureDecision) -> Reply {
    let step = world.record(task).attempt + 1;
    let read = world.contexts[&task].inbox.last().map(|word| word.number);
    response(world, |reply_to| Event::Procedure { reads_project: false, reply_to, task, step, read, decision })
}
