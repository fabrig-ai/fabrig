//! Explicit connector terminals belong to core bookkeeping even for live tasks
//! (`temper/docs/design/domain/forge/issues.md`; `jig/docs/design/domain/connectors.md`, 8).

use jig_domain_contract as contract;
use jig_domain_core as core;
use jig_domain_core::engine;
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token, Wall};
use temper_engine_domain_forge as forge;

pub(super) fn live_goal(tracked: Option<u32>) -> (crate::Domain, Env<crate::Limits>, u64) {
    live_task(tracked, tasks::Executor::Procedure { connector: 0, code: 1 })
}

pub(crate) fn live_task(tracked: Option<u32>, executor: tasks::Executor) -> (crate::Domain, Env<crate::Limits>, u64) {
    let (mut domain, env) = super::resume_fixture::root();
    let goal = make_task(&mut domain, &env, tracked, executor, tasks::Party::Deployment { project: 1 });
    (domain, env, goal)
}

pub(crate) fn make_task(
    domain: &mut crate::Domain,
    env: &Env<crate::Limits>,
    tracked: Option<u32>,
    executor: tasks::Executor,
    creator: tasks::Party,
) -> u64 {
    make_task_with_budget(domain, env, tracked, executor, creator, super::held_assignment().run.authority, 1)
}

pub(super) fn make_task_with_budget(
    domain: &mut crate::Domain,
    env: &Env<crate::Limits>,
    tracked: Option<u32>,
    executor: tasks::Executor,
    creator: tasks::Party,
    authority: tasks::Authority,
    budget: u64,
) -> u64 {
    let goal = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Task)
        .expect("fixture task number");
    let mut new = funded_task(goal, 1, executor, authority);
    new.tracked = tracked;
    new.numbers.budget = budget;
    new.spec.words = b"live goal".as_slice().into();
    start_task(domain, env, creator, [ReplyTo::new(Token::new(2)), ReplyTo::new(Token::new(3))], true, new);
    assert_eq!(domain.engine.core().tasks.task(goal).expect("live goal").tracked, tracked);
    goal
}

pub(crate) fn funded_task(
    number: u64,
    project: u32,
    executor: tasks::Executor,
    authority: tasks::Authority,
) -> tasks::New {
    tasks::New {
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        number,
        project,
        label: 0,
        flags: tasks::Flags::PLAIN,
        executor,
        llm: None,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: Box::new([]),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 1 },
        deadline: tasks::Deadline::Named,
        authority,
        numbers: tasks::Numbers { budget: 1, spent: 0, spent_below: 0, reserved: 0 },
        funder: tasks::Funder::Period { project, period: 1 },
        dependencies: Box::new([]),
        holdings: Box::new([]),
        wake: tasks::WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    }
}

/// A synthetic batch without a maker, a project read, or placements.
pub(crate) fn plain_task_batch(reply_to: ReplyTo, creator: tasks::Party, batch: Box<[tasks::New]>) -> tasks::Event {
    tasks::Event::Make { reads_project: false, maker: None, places: Box::new([]), reply_to, creator, batch }
}

pub(super) fn start_task(
    domain: &mut crate::Domain,
    env: &Env<crate::Limits>,
    creator: tasks::Party,
    [period_reply, make_reply]: [ReplyTo; 2],
    restoring: bool,
    new: tasks::New,
) {
    let project = new.project;
    let task_env = env.with(env.limits.tasks);
    let mut out = Queue::uncapped();
    for event in [
        restoring.then_some(tasks::Event::Restored),
        Some(tasks::Event::OpenPeriod { reply_to: period_reply, project, period: 1, budget: 100 }),
        Some(plain_task_batch(make_reply, creator, Box::new([new]))),
    ]
    .into_iter()
    .flatten()
    {
        tasks::step(&mut test_access::core_mut(&mut domain.engine).tasks, &task_env, event, &mut out);
        while out.pop().is_some() {}
    }
}

fn terminal(domain: &mut crate::Domain, env: &Env<crate::Limits>, goal: u64) -> core::Event {
    let when = Wall::from_nanos(1);
    assert_eq!(domain.forge.next_wall_deadline(), None);
    domain.forge.projection_after(goal, when);
    assert_eq!(domain.forge.next_wall_deadline(), Some(when));
    assert!(domain.engine.core().tasks.task(goal).is_some(), "terminal arrives while task is live");
    let mut out = Queue::uncapped();
    out.push(forge::Request::Up(contract::Up::Projections(contract::projections::Up::Settled { goal })));
    let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    crate::route::forge_route::outputs(domain, env, &mut decision, &mut out);
    let Some(crate::Work::Connector(
        connector,
        up @ contract::Up::Projections(contract::projections::Up::Settled { goal: received }),
    )) = domain.work.pop()
    else {
        panic!("explicit terminal must reach core while task is live");
    };
    assert_eq!(received, goal);
    assert_eq!(connector.0, domain.config.forge_connector);
    assert!(domain.work.is_empty());
    assert_eq!(domain.forge.next_wall_deadline(), None, "terminal cancels the forge timer");
    core::Event::Connector(connector, up)
}

#[test]
fn a_live_tracked_goal_forwards_its_explicit_terminal_and_cancels_its_timer() {
    let (mut domain, env, goal) = live_goal(Some(1));
    let event = terminal(&mut domain, &env, goal);
    let mut out = Queue::uncapped();
    engine::step(&mut domain.engine, &crate::limits::environment_core(&env), event, &mut out);
    assert!(out.is_empty());

    assert!(domain.engine.core().tasks.task(goal).is_some());
}

fn closing_projection() -> (crate::Domain, Env<crate::Limits>, core::ProjectionGoal) {
    let (domain, env, goal) = live_goal(None);
    let projection = core::ProjectionGoal {
        number: goal,
        project: 1,
        priority: 1,
        words: b"live goal".as_slice().into(),
        phase: tasks::Phase::Waiting,
    };
    let task = domain.engine.core().tasks.task(goal).unwrap().clone();
    let funding = *domain.engine.core().tasks.funding(task.funder).unwrap();
    let records = [
        crate::Record::Core(core::Record::Core(core::CoreRecord::Projection(core::ProjectionRecord::GoalWords {
            goal,
            task: goal,
            words: projection.words.clone(),
        }))),
        crate::Record::Core(core::Record::Core(core::CoreRecord::Projection(core::ProjectionRecord::TaskWords {
            goal,
            task: goal,
            words: projection.words.clone(),
        }))),
        crate::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(task)))),
        crate::Record::Core(core::Record::Tasks(tasks::Stored::Ledger(funding))),
        crate::Record::Core(core::Record::Core(core::CoreRecord::Projection(core::ProjectionRecord::GoalHot {
            goal: projection.hot(),
            pending: Box::new([domain.config.forge_connector]),
            changed: false,
            fed_at: None,
        }))),
        crate::Record::Core(core::Record::Core(core::CoreRecord::Projection(core::ProjectionRecord::TaskHot {
            goal,
            task: core::ProjectionTaskHot {
                number: goal,
                requester: tasks::Party::Deployment { project: 1 },
                phase: tasks::Phase::Waiting,
            },
        }))),
    ];
    let (domain, env) =
        super::resume_fixture::root_with_records(super::resume_fixture::config(7), &env.limits, &records);
    (domain, env, projection)
}

fn assert_forgotten(domain: &mut crate::Domain, env: &Env<crate::Limits>, goal: u64, event: core::Event) {
    let mut out = Queue::uncapped();
    engine::step(&mut domain.engine, &crate::limits::environment_core(env), event, &mut out);
    for key in [
        core::ProjectionKey::TaskWords { goal, task: goal },
        core::ProjectionKey::Task { goal, task: goal },
        core::ProjectionKey::GoalWords(goal),
        core::ProjectionKey::Goal(goal),
    ] {
        let Some(core::Request::Write(core::Write::Erase(core::Key::Core(core::CoreKey::Projection(received))))) =
            out.pop()
        else {
            panic!("core erases the retained projection row");
        };
        assert_eq!(received, key);
    }
    let Some(core::Request::Ask(
        connector,
        contract::Ask::Projections(contract::projections::Ask::Forget { goal: received }),
    )) = out.pop()
    else {
        panic!("core forgets the settled connector projection")
    };
    assert_eq!(received, goal);
    assert_eq!(connector.0, domain.config.forge_connector);
    assert!(out.is_empty());

    assert_eq!(domain.engine.core().tasks.task(goal).expect("untracking keeps task live").tracked, None);
}

#[test]
fn a_live_untracked_goal_settles_its_retained_core_projection() {
    let (mut domain, env, projection) = closing_projection();
    let event = terminal(&mut domain, &env, projection.number);
    assert_forgotten(&mut domain, &env, projection.number, event);
}

#[test]
fn a_closing_projection_without_a_home_forgets_its_last_feed() {
    let (mut domain, env, projection) = closing_projection();
    let goal = projection.number;
    assert!(domain.forge.home(projection.project).is_none());
    let decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
    let feed = core::ProjectionFeed { goal: projection, plan: Box::new([]), milestones: Box::new([]), closing: true };
    crate::route::forge_route::project_goal(&mut domain, &env, &feed, &decision);
    let Some(crate::Work::Connector(
        connector,
        up @ contract::Up::Projections(contract::projections::Up::Settled { .. }),
    )) = domain.work.pop()
    else {
        panic!("closing without a home still settles the projection through the connector port");
    };
    assert_eq!(connector.0, domain.config.forge_connector);
    assert!(domain.work.is_empty());
    assert_forgotten(&mut domain, &env, goal, core::Event::Connector(connector, up));
}
