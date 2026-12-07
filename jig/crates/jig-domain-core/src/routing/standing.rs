//! Transfer a leaver's standing work in the roster decision (jig/docs/design/domain/tasks/standing.md, 3).
use super::{children::append_tasks, flight::Internal};
use crate::{Core, Family, Limits, Output, fresh};
use alloc::boxed::Box;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo};

pub(super) fn move_leavers(
    core: &mut Core,
    env: &Env<Limits>,
    project: u32,
    preferred: Option<u64>,
    opened: Option<u64>,
) -> Queue<Output> {
    let mut out = Queue::uncapped();
    let Some(person) = owner(core, project, preferred) else { return out };
    let period = core.period(project);
    if let Some(opened) = opened
        && opened != period
    {
        return out;
    }
    let Some(ledger) = core.tasks.funding(tasks::Funder::Period { project, period }) else { return out };
    let period_budget = ledger.numbers.budget;
    let (_, pool) = core.person_pool(project, person);
    // A refusal keeps the roster and leaves the task eligible for the next scan.
    for task in core.tasks.person_standing_tasks(project) {
        let Some(operations) = operations(core, project, task, person) else { continue };
        let reply_to = ReplyTo::new(core.flights.internal(Internal::MoveStanding));
        let event = tasks::Event::Compound {
            reply_to,
            by: tasks::Party::Person(person),
            project,
            operations,
            period,
            pool_budget: pool.budget,
            period_budget,
        };
        append_tasks(core, env, event, &mut out);
    }
    out
}

fn owner(core: &Core, project: u32, preferred: Option<u64>) -> Option<u64> {
    let mut lowest: Option<u64> = None;
    for holding in core.people.project_members(project)? {
        if holding.role == people::Role::Owner {
            if preferred == Some(holding.person) {
                return preferred;
            }
            lowest = Some(lowest.unwrap_or(holding.person).min(holding.person));
        }
    }
    lowest
}

fn operations(core: &mut Core, project: u32, task: u64, person: u64) -> Option<List<tasks::Operation>> {
    let row = core.tasks.task(task)?;
    let tasks::Party::Person(previous) = row.requester else { return None };
    if core.people.role(previous, project).is_some() {
        return None;
    }
    let mut operations = List::uncapped();
    operations.push(tasks::Operation::Move(tasks::Move { task, reason: Box::new([]) })).expect("uncapped operations");
    for &delegate in &row.delegates {
        let Some(row) = core.tasks.task(delegate) else { continue };
        if row.executor() != tasks::Executor::Person(tasks::PersonAddress::Person(previous))
            || !core.tasks.takeover_state(delegate, person)
        {
            continue;
        }
        let revision = row.revisions.person;
        let message = fresh(&mut core.counters, Family::Message)?;
        operations
            .push(tasks::Operation::Amend(tasks::Amend {
                funder: None,
                task: delegate,
                message,
                stop_run: false,
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
                    addressed: Some(tasks::AddressChange { revision, address: tasks::PersonAddress::Person(person) }),
                    tracked: None,
                    instructions: None,
                    release: None,
                    spec: None,
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason: Box::new([]),
                }),
            }))
            .expect("uncapped operations");
    }
    Some(operations)
}
