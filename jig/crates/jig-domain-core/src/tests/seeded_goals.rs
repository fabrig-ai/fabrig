//! Application-made goals use their requester's money and identity (domain/authority.md, 6.3).
use super::*;
use crate::engine::{self, Class, Engine, Event, Peer, Request, application};
use crate::test_access;
use jig_domain_contract::{self as contract, Connector, procedures, settings::Budgets};

const DECLARED: Connector = Connector(1);

const TASK: u64 = 1;
const BUDGET: u64 = 4_000;
const CLOSER: tasks::Closer = tasks::Closer { connector: 1, code: 6 };

fn fixture() -> (Core, Limits) {
    parent_fixture(tree_core(), false)
}

fn parent_fixture((mut core, limits): (Core, Limits), permits: bool) -> (Core, Limits) {
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: 1, period: 2, budget: 20_000 },
    );
    let mut parent = new_row(&core, TASK, tasks::Funder::Period { project: 1, period: 2 }, None);
    parent.numbers.budget = 10_000;
    parent.authority.budget.spend = 10_000;
    parent.authority.delegation = tasks::Delegation {
        kinds: Box::new([tasks::AuthorityExecutor::Charter(1), tasks::AuthorityExecutor::Procedure(6)]),
        tasks: 8,
        depth: 4,
    };
    if permits {
        parent.authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Role(0)]);
    }
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([parent]));
    assert!(core.tasks.task(TASK).is_some());
    core.counters.deployment.tasks = TASK;
    (core, limits)
}

fn goal(context: &tasks::DelegationContext, budget: u64) -> connector::SeededGoal {
    connector::SeededGoal {
        charter: 1,
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"repair".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: 32 },
        authority: context.authority.clone(),
        llm: Some(tasks::LlmChoice {
            account: None,
            main: Some(tasks::ModelEffort { model: 0, effort: Some(1), speed: None }),
            subagents: Some(Box::new([])),
            later: None,
        }),
        budget,
        tracked: Some(7),
        label: 9,
        flags: tasks::Flags { listed: true, ended_by: tasks::EndedBy::Closer(CLOSER), ..tasks::Flags::PLAIN },
        holdings: Box::new([]),
    }
}

fn make_goal(engine: &mut Engine, env: &Env<Limits>, make: procedures::Up) -> Queue<Request> {
    let input = Event::Connector(DECLARED, contract::Up::Procedures(make));
    assert_eq!(engine::class(&input), Class::New);
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

#[test]
fn an_application_goal_is_one_agent_delegate_with_the_named_budget_and_settings() {
    let (mut core, limits) = fixture();
    let context = core.tasks.delegation(TASK).expect("live requester");
    let seed = core.repair_seed(1).expect("project repair seed");
    let number = seed.number();
    let resource = tasks::Name { connector: 1, path: Box::new([Box::from(*b"g")]) };
    let hold = tasks::HoldKind::Exclusive { taken: tasks::Taken::Waits };
    send_task(&mut core, &limits, tasks::Event::Resource { name: resource.clone(), hold });
    let mut asked = goal(&context, BUDGET);
    asked.holdings = Box::new([tasks::Holding::Write { resource, kind: 1, idle_bound: None }]);
    let spec = asked.spec.clone();
    let contract = asked.contract.clone();
    let llm = asked.llm.clone();
    let flags = asked.flags;
    let holdings = asked.holdings.clone();
    let mut authority = asked.authority.clone();
    authority.budget.spend = BUDGET;
    authority.delegation.depth = 3;
    let event = seed.goal(TASK, &context, asked, Budgets::On).expect("goal fits its requester");
    let procedures::Up::MakeSameDecision { creator, reply: None, ref batch } = event else {
        panic!("one seeded making")
    };
    assert_eq!(creator, tasks::Party::Task(TASK));
    assert_eq!(batch.len(), 1);
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    for request in &make_goal(&mut engine, &env, event) {
        if let Request::Now(Peer::Application(application::Out::RequestRefused { problem, .. })) = request {
            panic!("goal refused: {problem:?}");
        }
    }
    let core = test_access::core(&engine);
    let row = core.tasks.task(number).expect("agent goal admitted");
    assert_eq!(row.executor(), tasks::Executor::Agent { charter: 1 });
    assert_eq!(row.requester, tasks::Party::Task(TASK));
    assert_eq!(row.funder, tasks::Funder::Task(TASK));
    assert_eq!(row.numbers, tasks::Numbers { budget: BUDGET, spent: 0, spent_below: 0, reserved: 0 });
    assert_eq!(row.authority, authority);
    assert_eq!((&row.spec, &row.contract, row.llm()), (&spec, &contract, llm.as_ref()));
    assert_eq!((row.tracked, row.label, row.flags), (Some(7), 9, flags));
    assert_eq!(row.holdings, holdings);
    assert_eq!(row.wake, tasks::WakePolicy::DEFAULT);
    let parent = core.tasks.task(TASK).expect("requester live");
    assert_eq!(parent.numbers.reserved, context.numbers.reserved + BUDGET);
    assert_eq!(&*parent.delegates, &[number]);
}

fn work(context: &tasks::DelegationContext, budget: u64) -> Delegate {
    let asked = goal(context, budget);
    let recipe = tasks::Recipe {
        name: Box::from(*b"start"),
        template: tasks::RecipeTemplate {
            executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
            contract: asked.contract.clone(),
            shallower: 1,
            budget: tasks::TemplateBudget::Amount(budget),
            deadline: tasks::TemplateDeadline::None,
            tracked: asked.tracked,
            flags: asked.flags,
            label: asked.label,
            grace: None,
            llm: asked.llm.clone(),
            resources: Box::new([]),
            wake: None,
        },
        delegates: Box::new([]),
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([]),
    };
    let recipes = tasks::Recipes {
        origin: None,
        name: Box::from(*b"work"),
        shown: Box::new([]),
        source: Box::from(*b"application"),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([recipe]),
    };
    let mut authority = asked.authority;
    authority.budget.spend = budget;
    Delegate {
        wake_mark: false,
        charter: None,
        recipe: Some(Box::from(*b"start")),
        recipes: Some(Box::new(recipes)),
        executor: tasks::Executor::Agent { charter: 1 },
        charter_scope: tasks::CharterScope::Project,
        spec: asked.spec,
        contract: asked.contract,
        authority,
        deadline: tasks::Deadline::Named,
        llm: asked.llm,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: None,
        tracked: asked.tracked,
        label: asked.label,
        flags: asked.flags,
        budget: procedures::Budget::Named,
    }
}

#[test]
fn a_seeded_work_is_admitted_as_its_own_root_under_a_task() {
    let (mut core, limits) = fixture();
    let context = core.tasks.delegation(TASK).expect("live requester");
    let seed = core.repair_seed(1).expect("seed");
    let number = seed.number();
    let delegate = work(&context, BUDGET);
    let recipes = delegate.recipes.clone().expect("work recipes");
    let made =
        seed.work(TASK, &context, delegate, Box::new([]), Box::new([]), Wall::EPOCH, Budgets::On).expect("work fits");
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    assert_eq!(engine.core.check_make(&env.limits, &made), Ok(()));
    make_goal(&mut engine, &env, made);
    let core = test_access::core(&engine);
    let row = core.tasks.task(number).expect("the work was made");
    assert_eq!((row.work, row.root), (number, TASK));
    assert_eq!(row.recipe.as_deref(), Some(b"start".as_slice()));
    assert_eq!(row.funder, tasks::Funder::Task(TASK));
    assert_eq!(core.work(number), Some(recipes.as_ref()));
    assert!(core.work(TASK).is_none());
}

#[test]
fn a_seeded_goal_never_cuts_its_budget_to_fit_any_of_its_requesters_four_numbers() {
    let (mut core, _) = fixture();
    let mut context = core.tasks.delegation(TASK).expect("live requester");
    // Each debit alone takes the remaining amount from the exact fit to one short.
    for numbers in [
        tasks::Numbers { budget: BUDGET - 1, spent: 0, spent_below: 0, reserved: 0 },
        tasks::Numbers { budget: BUDGET, spent: 1, spent_below: 0, reserved: 0 },
        tasks::Numbers { budget: BUDGET, spent: 0, spent_below: 1, reserved: 0 },
        tasks::Numbers { budget: BUDGET, spent: 0, spent_below: 0, reserved: 1 },
    ] {
        context.numbers = numbers;
        let seed = core.repair_seed(1).expect("seed");
        assert_eq!(
            seed.goal(TASK, &context, goal(&context, BUDGET), Budgets::On).expect_err("one short"),
            tasks::Refusal::Funding
        );
    }
    context.numbers = tasks::Numbers { budget: 20_000, spent: 2_000, spent_below: 3_000, reserved: 5_000 };
    let seed = core.repair_seed(1).expect("seed");
    assert_eq!(
        seed.goal(TASK, &context, goal(&context, 12_000), Budgets::On).expect_err("only 10,000 left"),
        tasks::Refusal::Funding
    );
    let seed = core.repair_seed(1).expect("seed");
    assert!(seed.goal(TASK, &context, goal(&context, 10_000), Budgets::On).is_ok(), "exact remaining balance fits");
}

#[test]
fn seeded_goals_and_work_keep_their_named_budget_when_budgets_are_off() {
    for budgets in [Budgets::On, Budgets::Off] {
        for is_work in [false, true] {
            let (mut core, limits) = match budgets {
                Budgets::On => fixture(),
                Budgets::Off => parent_fixture(
                    tree_core_with_declarations(
                        Box::new([]),
                        Box::new([]),
                        &[],
                        &[],
                        &[],
                        limits().brief,
                        |config, _| config.budgets = Budgets::Off,
                    ),
                    false,
                ),
            };
            let context = core.tasks.delegation(TASK).expect("live requester");
            let budget = context.numbers.budget + 1;
            let seed = core.repair_seed(1).expect("seed");
            let number = seed.number();
            let seeded = if is_work {
                seed.work(TASK, &context, work(&context, budget), Box::new([]), Box::new([]), Wall::EPOCH, budgets)
            } else {
                seed.goal(TASK, &context, goal(&context, budget), budgets)
            };
            if budgets == Budgets::On {
                assert_eq!(seeded.unwrap_err(), tasks::Refusal::Funding);
            } else {
                let make = seeded.expect("the seed keeps the entire budget");
                let mut engine = Engine::from_core(core);
                let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
                assert_eq!(engine.core.check_make(&env.limits, &make), Ok(()));
                make_goal(&mut engine, &env, make);
                let core = test_access::core(&engine);
                let row = core.tasks.task(number).expect("the requested task was made");
                assert_eq!(row.numbers, tasks::Numbers { budget, spent: 0, spent_below: 0, reserved: 0 });
                assert_eq!(row.funder, tasks::Funder::Task(TASK));
                assert_eq!(core.tasks.task(TASK).expect("requester").numbers.reserved, budget);
            }
        }
    }
}

#[test]
fn check_make_refuses_the_same_model_as_the_making_without_changing_its_requester() {
    let (mut core, limits) = fixture();
    let context = core.tasks.delegation(TASK).expect("seeded goal fixture");
    let before = core.tasks.task(TASK).expect("seeded goal fixture").clone();
    let seed = core.repair_seed(1).expect("seeded goal fixture");
    let valid = seed.goal(TASK, &context, goal(&context, BUDGET), Budgets::On).expect("seeded goal fixture");
    assert_eq!(core.check_make(&limits, &valid), Ok(()));
    let seed = core.repair_seed(1).expect("seeded goal fixture");
    let number = seed.number();
    let mut asked = goal(&context, BUDGET);
    asked.authority.models = tasks::Models::NONE;
    let mut made = seed.goal(TASK, &context, asked, Budgets::On).expect("seeded goal fixture");
    let request = name_goal_reply(&mut made, number);
    let why = tasks::Refusal::Llm { model: 0, why: tasks::LlmFault::Authority };
    assert_eq!(core.check_make(&limits, &made), Err(why));
    assert_eq!(core.tasks.task(TASK), Some(&before));
    assert!(core.tasks.task(number).is_none());
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let out = make_goal(&mut engine, &env, made);
    assert_eq!(make_refusal(&out), Some((request, tasks::Problem::new(None, why))));
    assert_eq!(test_access::core(&engine).tasks.task(TASK), Some(&before));
    assert!(test_access::core(&engine).tasks.task(number).is_none());
}

fn name_goal_reply(make: &mut procedures::Up, number: u64) -> Token {
    let procedures::Up::MakeSameDecision { reply, .. } = make else { panic!("one same-decision making") };
    let request = Token::new(number);
    *reply = Some(ReplyTo::new(request));
    request
}

fn goal_with_unreported_holding() -> (Core, Env<Limits>, u64, tasks::Name, procedures::Up) {
    let (mut core, limits) = fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let context = core.tasks.delegation(TASK).expect("seeded goal fixture");
    let seed = core.repair_seed(1).expect("seeded goal fixture");
    let number = seed.number();
    let resource = tasks::Name { connector: 1, path: Box::new([Box::from(*b"g")]) };
    let mut asked = goal(&context, BUDGET);
    asked.holdings = Box::new([tasks::Holding::Write { resource: resource.clone(), kind: 1, idle_bound: None }]);
    let make = seed.goal(TASK, &context, asked, Budgets::On).expect("fits the requester");
    (core, env, number, resource, make)
}

fn make_refusal(out: &Queue<Request>) -> Option<(Token, tasks::Problem)> {
    let mut refusal = None;
    for output in out {
        if let Request::Now(Peer::Application(application::Out::RequestRefused { request, problem })) = output {
            assert!(refusal.is_none(), "one terminal reply: {out:?}");
            refusal = Some((*request, problem.clone()));
        }
    }
    refusal
}

#[test]
fn a_same_decision_make_refuses_an_unreported_holding_immediately() {
    let (core, env, number, _, mut make) = goal_with_unreported_holding();
    let before = core.tasks.task(TASK).expect("requester").numbers;
    let request = name_goal_reply(&mut make, number);
    let mut engine = Engine::from_core(core);

    let out = make_goal(&mut engine, &env, make);

    assert_eq!(make_refusal(&out), Some((request, tasks::Problem::new(None, tasks::Refusal::Unreported))));
    let core = test_access::core(&engine);
    assert_eq!(core.awaiting_resources_flights(), 0);
    assert_eq!(core.tasks.pinned_reports(), 0);
    assert!(core.tasks.task(number).is_none());
    assert_eq!(core.tasks.task(TASK).expect("requester").numbers, before);
}

#[test]
fn an_ordinary_connector_make_keeps_its_reply_until_report_expiry() {
    let (core, mut env, number, _, make) = goal_with_unreported_holding();
    let procedures::Up::MakeSameDecision { creator, batch, .. } = make else { panic!("translated batch fixture") };
    let request = Token::new(number);
    let mut engine = Engine::from_core(core);
    let out = make_goal(
        &mut engine,
        &env,
        procedures::Up::Make {
            creator,
            batch,
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply: Some(ReplyTo::new(request)),
        },
    );
    assert!(make_refusal(&out).is_none(), "the named reply must wait: {out:?}");
    env.now = env.now.saturating_add(env.limits.tasks.hold_wait);
    let mut expired = Queue::uncapped();
    engine::fire(&mut engine, &env, Timer::Resources, &mut expired);

    let problem = tasks::Problem::naming(Some(number), tasks::Refusal::Unreported, &[number]);
    assert_eq!(make_refusal(&expired), Some((request, problem)));
    let core = test_access::core(&engine);
    assert_eq!(core.awaiting_resources_flights(), 0);
    assert_eq!(core.tasks.pinned_reports(), 0);
    assert!(core.tasks.task(number).is_none());
}

#[test]
fn check_make_requires_the_resource_report_before_saying_a_goal_can_be_made() {
    let (mut core, env, number, resource, make) = goal_with_unreported_holding();
    assert_eq!(core.check_make(&env.limits, &make), Err(tasks::Refusal::Unreported));
    connector_step(
        &mut core,
        &env,
        resource.connector,
        contract::Up::Resources(contract::resources::Up::Resource {
            project: 1,
            name: resource.clone(),
            role: connector::ResourceRole::Unavailable,
            hold: connector::HoldKind::Shared,
        }),
    );
    assert_eq!(core.check_make(&env.limits, &make), Err(tasks::Refusal::ResourceUnavailable));
    connector_step(
        &mut core,
        &env,
        resource.connector,
        contract::Up::Resources(contract::resources::Up::Resource {
            project: 1,
            name: resource,
            role: connector::ResourceRole::Owned,
            hold: connector::HoldKind::Shared,
        }),
    );
    assert_eq!(core.check_make(&env.limits, &make), Ok(()));
    let mut engine = Engine::from_core(core);
    make_goal(&mut engine, &env, make);
    let row = test_access::core(&engine).tasks.task(number).expect("reported making fits");
    assert!(row.holdings.is_empty(), "both paths normalize shared resources");
}

#[test]
fn a_seeded_goal_requires_lifetime_room_and_a_delegation_level() {
    let (mut core, _) = fixture();
    let mut context = core.tasks.delegation(TASK).expect("live requester");
    context.tasks_left = 0;
    let seed = core.repair_seed(1).expect("seed");
    assert_eq!(
        seed.goal(TASK, &context, goal(&context, BUDGET), Budgets::On).expect_err("no task left"),
        tasks::Refusal::Tree
    );
    context.tasks_left = 1;
    context.authority.delegation.depth = 0;
    let seed = core.repair_seed(1).expect("seed");
    assert_eq!(
        seed.goal(TASK, &context, goal(&context, BUDGET), Budgets::On).expect_err("no level left"),
        tasks::Refusal::Depth
    );
    context.authority.delegation.depth = 1;
    let seed = core.repair_seed(1).expect("seed");
    let procedures::Up::MakeSameDecision { batch, .. } =
        seed.goal(TASK, &context, goal(&context, BUDGET), Budgets::On).expect("last level fits")
    else {
        panic!("making")
    };
    assert_eq!(batch.first().expect("one goal").authority.delegation.depth, 0);
}

fn person_core() -> (Core, Limits) {
    approval_core(true)
}

fn approval_core(project_allows_owners: bool) -> (Core, Limits) {
    let (_, mut limits) = tree_core();
    admit_person_reports(&mut limits);
    limits.authority.executors = limits.authority.executors.max(3);
    limits.tasks.executor_kinds = limits.tasks.executor_kinds.max(3);
    let mut config = config(17);
    let role = authority::Executor::Role(0);
    let policy = &mut config.seed_projects[0].policy.policy;
    let without_role =
        || -> Box<[_]> { Box::new([authority::Executor::Charter(1), authority::Executor::Procedure(1)]) };
    let with_role =
        || -> Box<[_]> { Box::new([authority::Executor::Charter(1), authority::Executor::Procedure(1), role]) };
    config.defaults.rules.ceiling.delegation.kinds = with_role();
    for given in [&mut policy.ceiling, &mut policy.roles[0].authority] {
        given.delegation.kinds = if project_allows_owners { with_role() } else { without_role() };
    }
    let declarations = fixture_declarations(&config, &[], &[], &[]);
    let mut core = core_with_declarations(config, &limits, &declarations);
    send_task(&mut core, &limits, tasks::Event::Check);
    send_task(&mut core, &limits, tasks::Event::Restored);
    (core, limits)
}

fn question_spec() -> tasks::Spec {
    tasks::Spec {
        words: b"Should I keep it?".as_slice().into(),
        job: None,
        asks: false,
        parameters: Box::new([]),
        inputs: Box::new([]),
    }
}

#[test]
fn a_seeded_person_task_uses_the_callers_tree_and_needs_its_persons_role() {
    for permits in [false, true] {
        let (mut core, mut limits) = parent_fixture(person_core(), permits);
        admit_person_reports(&mut limits);
        let mut context = core.tasks.delegation(TASK).expect("requester");
        let contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
        let person = tasks::PersonAddress::Person(1);
        let seed = core.application_delegate_seed(TASK).expect("person seed");
        let number = seed.number();
        let made = seed.person(TASK, &context, person, question_spec(), contract.clone()).expect("person delegate");
        context.tasks_left = 0;
        let exhausted = core.application_delegate_seed(TASK).expect("person seed");
        assert_eq!(exhausted.person(TASK, &context, person, question_spec(), contract), Err(tasks::Refusal::Tree));
        if permits {
            assert_eq!(core.check_make(&limits, &made), Ok(()));
            let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
            let mut engine = Engine::from_core(core);
            make_goal(&mut engine, &env, made);
            let row = crate::test_access::core(&engine).tasks.task(number).expect("person was made");
            assert_eq!(row.executor(), tasks::Executor::Person(person));
            assert_eq!(row.requester, tasks::Party::Task(TASK));
            assert_eq!(row.funder, tasks::Funder::Task(TASK));
            assert_eq!(row.numbers.budget, 0);
            assert_eq!(row.authority.tools, tasks::Tools(0));
            assert_eq!(row.authority.delegation, tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 });
        } else {
            assert_eq!(core.check_make(&limits, &made), Err(tasks::Refusal::Executor));
            assert!(core.tasks.task(number).is_none());
        }
    }
}

#[test]
fn a_partys_question_preflights_an_unopened_pool_and_uses_create_authority() {
    let (mut core, mut limits) = person_core();
    admit_person_reports(&mut limits);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let (pool, _) = core.person_pool(1, 1);
    let period = tasks::Funder::Period { project: 1, period: core.period(1) };
    assert!(core.tasks.funding(period).is_none());
    assert!(core.tasks.funding(pool).is_none());
    let refusal = core.prepare_party_person(
        &env,
        1,
        1,
        tasks::PersonAddress::Person(u64::MAX),
        question_spec().words,
        tasks::REPORT_FLOOR,
    );
    assert!(refusal.is_err(), "ordinary Create does not address a person who does not exist");
    assert!(core.tasks.funding(pool).is_none());
    let address = tasks::PersonAddress::Role(0);
    let prepared = core
        .prepare_party_person(&env, 1, 1, address, question_spec().words, tasks::REPORT_FLOOR)
        .expect("owner Create");
    let number = prepared.number();
    let reply = core.bind_make_reply(None);
    let made = procedures::Up::MakePartyPerson(Box::new(prepared.bind(reply)));
    assert!(core.tasks.funding(pool).is_none(), "preflight must not open the pool");
    assert!(core.tasks.task(number).is_none());
    let mut engine = Engine::from_core(core);
    make_goal(&mut engine, &env, made);
    let row =
        crate::test_access::core(&engine).tasks.task(number).expect("question created with the newly opened pool");
    assert_eq!(row.requester, tasks::Party::Person(1));
    assert_eq!(row.executor(), tasks::Executor::Person(address));
    assert_eq!(row.funder, pool);
    assert_eq!(row.numbers.budget, 0);
    assert!(crate::test_access::core(&engine).tasks.funding(pool).is_some());
    assert!(crate::test_access::core(&engine).tasks.funding(period).is_some());
}

#[test]
fn a_seed_exchange_returns_the_same_project_seed_without_advancing_other_work() {
    use procedures::SeedAsk;
    let (mut expected, _) = fixture();
    let (core, limits) = fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut engine = Engine::from_core(core);
    let funded = [
        (SeedAsk::Repair { project: 1 }, expected.repair_seed(1)),
        (SeedAsk::Procedure { project: 1 }, expected.procedure_seed(1)),
        (SeedAsk::RepairOrProcedure { project: 1 }, expected.repair_seed(1)),
        (SeedAsk::Procedure { project: u32::MAX }, None),
    ];
    for (index, (ask, seed)) in funded.into_iter().enumerate() {
        let request = Token::new(42 + u64::try_from(index).expect("table index"));
        assert_engine_seed(&mut engine, &env, request, ask, seed.as_ref());
    }
    assert_eq!(
        test_access::core(&engine).counters.deployment,
        expected.counters.deployment,
        "unused seeds still take numbers"
    );

    for core in [&mut expected, (&mut engine.core)] {
        send_task(
            core,
            &limits,
            tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: 1, period: 3, budget: 0 },
        );
    }
    assert!(expected.repair_seed(1).is_none(), "the new period cannot fund a repair");
    let procedure = expected.procedure_seed(1).expect("a procedure needs no spend");
    assert_engine_seed(&mut engine, &env, Token::new(46), SeedAsk::RepairOrProcedure { project: 1 }, Some(&procedure));
    let procedure = expected.procedure_seed(1).expect("the same fallback for a delegate seed");
    assert_engine_seed(
        &mut engine,
        &env,
        Token::new(47),
        SeedAsk::Delegate { project: 1, owner: u64::MAX },
        Some(&procedure),
    );
}

#[test]
fn a_delegate_seed_carries_its_live_owners_delegation() {
    let (mut reference, _) = fixture();
    let (core, limits) = fixture();
    let stored = core.tasks.delegation(TASK).expect("live agent owner");
    let mut expected = stored.clone();
    // The owner's stored closer kind is outside the seed's current ceilings.
    expected.authority.delegation.kinds = Box::new([tasks::AuthorityExecutor::Charter(1)]);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut engine = Engine::from_core(core);
    let (seed, delegation) =
        exchange_seed(&mut engine, &env, Token::new(42), procedures::SeedAsk::Delegate { project: 1, owner: TASK });
    let seed = seed.expect("funded repair seed");
    assert_eq!(Some(seed.as_ref()), reference.repair_seed(1).as_ref());
    assert_eq!(delegation.as_deref(), Some(&expected));
    assert_eq!(test_access::core(&engine).tasks.delegation(TASK), Some(stored));
    let delegation = delegation.expect("live owner's delegation");
    let number = seed.number();
    let asked = goal(&delegation, BUDGET);
    let make = seed
        .delegate(TASK, &delegation, DECLARED.0, CLOSER.code, asked.spec, asked.contract, Budgets::On)
        .expect("procedure delegate fits the returned delegation");
    drop(make_goal(&mut engine, &env, make));
    let row = test_access::core(&engine).tasks.task(number).expect("procedure delegate admitted");
    assert_eq!(row.requester, tasks::Party::Task(TASK));
}

fn assert_engine_seed(
    engine: &mut Engine,
    env: &Env<Limits>,
    request: Token,
    ask: procedures::SeedAsk,
    expected: Option<&procedures::RepairSeed>,
) {
    let (seed, delegation) = exchange_seed(engine, env, request, ask);
    assert_eq!(seed.as_deref(), expected);
    assert_eq!(delegation, None);
}

fn exchange_seed(
    engine: &mut Engine,
    env: &Env<Limits>,
    request: Token,
    ask: procedures::SeedAsk,
) -> (Option<Box<procedures::RepairSeed>>, Option<Box<procedures::DelegationContext>>) {
    let input = Event::Connector(DECLARED, contract::Up::Procedures(procedures::Up::Seed { request, ask }));
    assert_eq!(engine::class(&input), Class::Taken);
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    assert!(out.len() == 1, "the single reply leaves in this step: {out:?}");
    let Some(Request::Ask(
        connector,
        contract::Ask::Procedures(procedures::Ask::Seeded { request: answered, seed, delegation }),
    )) = out.pop()
    else {
        panic!("seed notification")
    };
    assert_eq!((connector, answered), (DECLARED, request));
    (seed, delegation)
}

#[test]
fn a_seeded_goal_binds_an_internal_admission_reply_when_the_engine_takes_make() {
    let (mut core, limits) = fixture();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let context = core.tasks.delegation(TASK).expect("live requester");
    let seed = core.repair_seed(1).expect("funded repair");
    let number = seed.number();
    let mut bad = goal(&context, BUDGET);
    bad.authority.models = tasks::Models::NONE;
    let make = seed.goal(TASK, &context, bad, Budgets::On).expect("the goal fits before admission");
    let mut engine = Engine::from_core(core);
    let out = make_goal(&mut engine, &env, make);
    assert!(test_access::core(&engine).tasks.task(number).is_none(), "admission refused the model");
    let mut refused = false;
    for output in &out {
        if let Request::Now(Peer::Application(application::Out::RequestRefused { request, problem })) = output {
            assert_ne!(*request, Token::new(number), "the refusal names an internal admission, not the seed");
            assert_eq!(problem.why, tasks::Refusal::Llm { model: 0, why: tasks::LlmFault::Authority });
            refused = true;
        }
    }
    assert!(refused, "the seeded goal has an admission reply: {out:?}");
}

fn question_outcome(
    engine: &mut Engine,
    env: &Env<Limits>,
    by: procedures::QuestionBy,
    address: tasks::PersonAddress,
) -> Result<u64, procedures::PersonQuestionRefused> {
    let request = Token::new(67);
    let mut out = make_goal(
        engine,
        env,
        procedures::Up::MakePersonQuestion(Box::new(procedures::PersonQuestion {
            request,
            by,
            project: 1,
            address,
            words: question_spec().words,
            report: tasks::REPORT_FLOOR,
        })),
    );
    let mut answer = None;
    while let Some(row) = out.pop() {
        if let Request::Ask(
            DECLARED,
            contract::Ask::Procedures(procedures::Ask::PersonQuestionMade { request: answered, made }),
        ) = row
        {
            assert_eq!(answered, request);
            assert!(answer.replace(made).is_none());
        }
    }
    answer.expect("one outcome for the question")
}

#[test]
fn an_application_question_returns_the_made_task_or_the_tasks_refusal() {
    for permits in [false, true] {
        let (core, limits) = parent_fixture(person_core(), permits);
        let mut engine = Engine::from_core(core);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let address = tasks::PersonAddress::Person(1);
        let outcome = question_outcome(&mut engine, &env, procedures::QuestionBy::Task(TASK), address);
        if permits {
            let number = outcome.expect("one question made for the run");
            let row = engine.core.tasks.task(number).expect("the answer names the created question");
            assert_eq!(
                (row.requester, row.funder, row.executor(), row.numbers.budget),
                (tasks::Party::Task(TASK), tasks::Funder::Task(TASK), tasks::Executor::Person(address), 0)
            );
        } else {
            assert_eq!(outcome, Err(procedures::PersonQuestionRefused::Task(tasks::Refusal::Executor)));
            assert_eq!(engine.core.tasks.live_delegate_count(engine.core.tasks.task(TASK).unwrap()), 0);
        }
    }
}

#[test]
fn a_party_question_opens_funding_only_when_it_is_made() {
    let (core, limits) = person_core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let (pool, _) = core.person_pool(1, 1);
    let period = tasks::Funder::Period { project: 1, period: core.period(1) };
    let mut engine = Engine::from_core(core);
    let by = procedures::QuestionBy::Party(1);
    let refused = question_outcome(&mut engine, &env, by, tasks::PersonAddress::Person(u64::MAX));
    let Err(procedures::PersonQuestionRefused::Party(_)) = refused else { panic!("party refusal: {refused:?}") };
    assert!(engine.core.tasks.funding(pool).is_none());
    assert!(engine.core.tasks.funding(period).is_none());
    let address = tasks::PersonAddress::Role(0);
    let made = question_outcome(&mut engine, &env, by, address).expect("owner's question made");
    let row = engine.core.tasks.task(made).unwrap();
    assert_eq!(
        (row.requester, row.funder, row.executor(), row.numbers.budget),
        (tasks::Party::Person(1), pool, tasks::Executor::Person(address), 0)
    );
    assert!(engine.core.tasks.funding(pool).is_some());
    assert!(engine.core.tasks.funding(period).is_some());
}

fn approval_fixture(project_allows_owners: bool, executor: tasks::Executor, room: u32, depth: u32) -> (Core, Limits) {
    let (mut core, limits) = approval_core(project_allows_owners);
    send_task(
        &mut core,
        &limits,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(1)), project: 1, period: 2, budget: 20_000 },
    );
    let mut parent = new_row(&core, TASK, tasks::Funder::Period { project: 1, period: 2 }, None);
    parent.executor = executor;
    parent.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: room, depth };
    fixtures::make_batch(&mut core, &limits, tasks::Party::Person(1), Box::new([parent]));
    assert!(core.tasks.task(TASK).is_some());
    core.counters.deployment.tasks = TASK;
    (core, limits)
}

const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: DECLARED.0, code: 1 };

fn approval_contract() -> tasks::Contract {
    tasks::Contract::Approval {
        state: b"the procedure's state".as_slice().into(),
        part: Part { connector: DECLARED.0, kind: PartKind::Procedure, key: PartKey::Number(TASK) },
    }
}

fn prepared_approval(core: &mut Core, contract: tasks::Contract) -> (u64, procedures::Up) {
    let mut context = core.tasks.delegation(TASK).expect("asking task");
    // Also exercise final admission when an application builds a request with an out-of-date seed context.
    context.tasks_left = 4;
    context.authority.delegation.depth = 2;
    let seed = core.application_delegate_seed(TASK).expect("person seed");
    let number = seed.number();
    let made = seed.person(TASK, &context, tasks::PersonAddress::Role(0), question_spec(), contract).unwrap();
    (number, made)
}

fn check_approval(
    core: Core,
    limits: &Limits,
    number: u64,
    made: procedures::Up,
    expected: Result<(), tasks::Refusal>,
) {
    assert_eq!(core.check_make(limits, &made), expected, "preflight");
    let mut engine = Engine::from_core(core);
    make_goal(&mut engine, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits }, made);
    if expected.is_ok() {
        let made = test_access::core(&engine).tasks.task(number).expect("admitted by the making");
        assert_eq!(made.requester, tasks::Party::Task(TASK));
        assert_eq!(made.executor(), tasks::Executor::Person(tasks::PersonAddress::Role(0)));
        assert_eq!(made.contract, approval_contract());
    } else {
        assert!(test_access::core(&engine).tasks.task(number).is_none(), "refused by the making");
    }
    assert!(
        test_access::core(&engine).tasks.task(TASK).unwrap().authority.delegation.kinds.is_empty(),
        "the parent gains no role"
    );
}

#[test]
fn a_procedure_can_ask_for_approval_without_delegation_to_the_role() {
    let (mut core, limits) = approval_fixture(true, PROCEDURE, 4, 2);
    let (number, made) = prepared_approval(&mut core, approval_contract());
    check_approval(core, &limits, number, made, Ok(()));
}

#[test]
fn a_procedures_approval_cannot_pass_the_current_project_ceiling() {
    let (mut core, limits) = approval_fixture(false, PROCEDURE, 4, 2);
    let (number, made) = prepared_approval(&mut core, approval_contract());
    check_approval(core, &limits, number, made, Err(tasks::Refusal::Executor));
}

#[test]
fn a_report_or_an_agents_approval_still_needs_the_role_in_its_delegation() {
    for (executor, contract) in [
        (PROCEDURE, tasks::Contract::Report { words: 32 }),
        (tasks::Executor::Agent { charter: 1 }, approval_contract()),
    ] {
        let (mut core, limits) = approval_fixture(true, executor, 4, 2);
        let (number, made) = prepared_approval(&mut core, contract);
        check_approval(core, &limits, number, made, Err(tasks::Refusal::Executor));
    }
}

#[test]
fn an_approval_with_authority_or_about_another_part_still_needs_the_role() {
    for case in 0_u32..8 {
        let (mut core, limits) = approval_fixture(true, PROCEDURE, 4, 2);
        let (number, mut made) = prepared_approval(&mut core, approval_contract());
        let procedures::Up::MakeApplicationDelegate { batch, .. } = &mut made else { panic!("a seeded ask") };
        let member = batch.first_mut().unwrap();
        match case {
            0 => {
                member.authority.budget.spend = 1;
                member.numbers.budget = 1;
            }
            1 => member.authority.tools = tasks::Tools(1),
            2 => {
                member.authority.grants = Box::new([tasks::Grant {
                    connector: DECLARED.0,
                    kind: 1,
                    pattern: tasks::Pattern {
                        segments: Box::new([]),
                        last: tasks::Last::Exact(b"own".as_slice().into()),
                    },
                }]);
            }
            3 => member.authority.notes = tasks::Scopes::GOAL,
            4 => member.authority.delegation.tasks = 1,
            5 => member.authority.delegation.depth = 1,
            6 => member.authority.models = tasks::Models::All,
            7 => {
                let tasks::Contract::Approval { part, .. } = &mut member.contract else { panic!("approval") };
                part.key = PartKey::Number(TASK.saturating_add(1));
            }
            _ => unreachable!(),
        }
        check_approval(core, &limits, number, made, Err(tasks::Refusal::Executor));
    }
}

#[test]
fn a_procedures_approval_still_needs_tree_room_and_a_level() {
    for (room, depth, why) in [(0, 2, tasks::Refusal::Tree), (4, 0, tasks::Refusal::Depth)] {
        let (mut core, limits) = approval_fixture(true, PROCEDURE, room, depth);
        let context = core.tasks.delegation(TASK).unwrap();
        let seed = core.application_delegate_seed(TASK).unwrap();
        assert_eq!(
            seed.person(TASK, &context, tasks::PersonAddress::Role(0), question_spec(), approval_contract()),
            Err(why)
        );
        let (number, made) = prepared_approval(&mut core, approval_contract());
        check_approval(core, &limits, number, made, Err(why));
    }
}

#[test]
fn a_task_approval_answers_its_preflight_and_tells_the_procedure_of_the_made_delegate() {
    for allowed in [true, false] {
        let (core, limits) = approval_fixture(allowed, PROCEDURE, 4, 2);
        let mut engine = Engine::from_core(core);
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let tasks::Contract::Approval { state, part } = approval_contract() else { unreachable!() };
        let request = Token::new(67);
        let out = make_goal(
            &mut engine,
            &env,
            procedures::Up::MakePersonApproval(Box::new(procedures::PersonApproval {
                request,
                task: TASK,
                address: tasks::PersonAddress::Role(0),
                words: question_spec().words,
                state,
                part,
            })),
        );
        let mut answer = None;
        let mut moved = None;
        for output in &out {
            if let Request::Ask(DECLARED, contract::Ask::Procedures(ask)) = output {
                if let procedures::Ask::PersonQuestionMade { request: answered, made } = ask {
                    assert_eq!(*answered, request);
                    assert!(answer.replace(made).is_none());
                } else if let procedures::Ask::DelegateMoved { task: TASK, context } = ask {
                    assert!(moved.replace(context).is_none());
                }
            }
        }
        let tasks = &test_access::core(&engine).tasks;
        if allowed {
            let child = *answer.expect("the approval answers").as_ref().expect("approval admitted");
            assert_eq!(tasks.task(child).unwrap().contract, approval_contract());
            let moved = moved.expect("the made delegate tells its procedure in this decision");
            assert_eq!(moved.delegates.first().unwrap().task, child);
            assert_eq!(moved.delegates.first().unwrap().contract, approval_contract());
        } else {
            assert_eq!(answer, Some(&Err(procedures::PersonQuestionRefused::Task(tasks::Refusal::Executor))));
            assert!(tasks.task(TASK).unwrap().delegates.is_empty());
            assert!(moved.is_none());
        }
    }
}
