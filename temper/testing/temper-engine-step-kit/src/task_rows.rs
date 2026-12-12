//! Make and restore task rows for engine step fixtures without starting the root.
use jig_domain_tasks as tasks;
pub use jig_domain_tasks::Domain as Tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;

#[must_use]
pub fn empty(limits: &Limits, seed: u64) -> tasks::Domain {
    tasks::Domain::new(
        &limits.tasks,
        tasks::Kept { revisions: limits.settings.revisions, versions: limits.settings.versions },
        seed,
        0,
        Box::new([]),
        Box::new([]),
    )
}

/// Live deployment procedure on project 1, for tests that edit and restore its row.
#[must_use]
pub fn live_procedure(env: &Env<Limits>, number: u64, connector: u16, code: u32) -> tasks::Domain {
    use crate::assignment::{funded_task, held_assignment};
    let mut domain = empty(&env.limits, 7);
    let project = 1;
    let mut new =
        funded_task(number, project, tasks::Executor::Procedure { connector, code }, held_assignment().run.authority);
    new.spec.words = b"live goal".as_slice().into();
    let task_env = env.with(env.limits.tasks);
    for event in [
        tasks::Event::Check,
        tasks::Event::Restored,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project, period: 1, budget: 100 },
        tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: ReplyTo::new(Token::new(3)),
            creator: tasks::Party::Deployment { project },
            batch: Box::new([new]),
        },
    ] {
        tasks::step(&mut domain, &task_env, event, &mut Queue::uncapped());
    }
    assert_eq!(domain.task(number).expect("live procedure").tracked, None);
    domain
}

/// Give the forge the same procedure context and offer it would receive from the root.
pub fn tell_procedure(forge: &mut forge::Domain, domain: &Tasks, connector: u16, task: u64) {
    let Some(context) = domain.run_context(task) else { return };
    if let tasks::Executor::Procedure { connector: owner, .. } = context.executor
        && owner == connector
    {
        if let Some((connector, code, step)) = domain.procedure_due(task) {
            forge.offer_procedure_step(connector, code, step, context);
        } else {
            if let Some((_, _, step)) = forge.offered_step(task) {
                forge.answer_procedure_step(task, step);
            }
            forge.keep_procedure_context(context);
        }
    }
}

/// Restore live rows, without mixing their outputs into the root's work queue.
#[must_use]
pub fn restore_live(
    domain: &mut tasks::Domain,
    env: &Env<Limits>,
    rows: Box<[tasks::TaskRecord]>,
) -> Queue<tasks::Request> {
    let mut out = Queue::uncapped();
    let task_env = env.with(env.limits.tasks);
    for row in rows {
        tasks::step(domain, &task_env, tasks::Event::Restore { record: tasks::Stored::Live(Box::new(row)) }, &mut out);
    }
    out
}
