//! The application's own delegate in a work (jig/docs/design/domain/tasks/recipes.md, 4).
use jig_core_world::fixtures::{CONNECTOR, PROJECT, live_row, member};
use jig_core_world::{
    test_support::request_seed,
    world::{Setup, World},
};
use jig_domain_contract as jig;
use jig_domain_contract::settings::Budgets;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Token};

const CODE: u32 = 1;
const PROCEDURE: tasks::Executor = tasks::Executor::Procedure { connector: CONNECTOR, code: CODE };
const AGENT: tasks::Executor = tasks::Executor::Agent { charter: 1 };
const START: &[u8] = b"start";

fn work(world: &mut World) -> u64 {
    let agent = member(world, AGENT, b"start a work");
    let recipes = tasks::Recipes {
        origin: None,
        name: b"sample".as_slice().into(),
        shown: Box::new([]),
        source: b"application source".as_slice().into(),
        revision: 1,
        parameters: Box::new([]),
        recipes: Box::new([tasks::Recipe {
            name: START.into(),
            template: tasks::RecipeTemplate {
                executor: tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(1)),
                contract: agent.contract.clone(),
                flags: agent.flags,
                label: agent.label,
                shallower: 1,
                budget: tasks::TemplateBudget::Given,
                deadline: tasks::TemplateDeadline::Given,
                tracked: None,
                grace: None,
                llm: None,
                resources: Box::new([]),
                wake: agent.wake,
            },
            delegates: Box::new([]),
            gathers: None,
            kinds: Box::new([]),
            parameters: Box::new([]),
        }]),
    };
    make_work(world, agent, recipes, START)
}

pub(crate) fn make_work(world: &mut World, agent: core::Delegate, recipes: tasks::Recipes, start: &[u8]) -> u64 {
    let env = world.env();
    let seed = request_seed(
        world.domain.engine_mut(),
        &env.with(env.limits.engine),
        CONNECTOR,
        jig::procedures::SeedAsk::Repair { project: PROJECT },
    )
    .expect("project funds a work");
    let number = seed.number();
    let make = jig::procedures::Up::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        creator: tasks::Party::Deployment { project: PROJECT },
        reply: Some(ReplyTo::new(Token::new(number))),
        batch: Box::new([tasks::New {
            wake_mark: false,
            recipe: Some(start.into()),
            recipes: Some(Box::new(recipes)),
            symbols: Box::new([]),
            charter: None,
            cadence: None,
            charter_scope: agent.charter_scope,
            number,
            project: PROJECT,
            executor: AGENT,
            spec: agent.spec,
            contract: agent.contract,
            numbers: tasks::Numbers { budget: seed.budget, spent: 0, spent_below: 0, reserved: 0 },
            authority: seed.authority,
            funder: seed.funder,
            deadline: agent.deadline,
            label: agent.label,
            flags: agent.flags,
            llm: None,
            dependencies: Box::new([]),
            holdings: Box::new([]),
            wake: agent.wake.expect("fixture wake"),
            recurring: None,
            tracked: None,
        }]),
    };
    assert_eq!(world.domain.core().check_make(&env.limits.engine, &make), Ok(()));
    world.send(root::Event::connector_up(CONNECTOR, jig::Up::Procedures(make)));
    assert_eq!(live_row(world, number).work, number);
    number
}

fn delegate(world: &mut World, key: core::CallKey, child: core::Delegate) -> &core::CallPart {
    world.send(world.run_act(
        key,
        ReplyTo::new(Token::new(9_000 + u64::from(key.completion))),
        jig::ops::Op::Create { batch: jig::ops::Batch::Tasks(Box::new([child])) },
        None,
    ));
    &world.answers.last().expect("the run's delegation answered").2
}

#[test]
fn a_root_made_delegate_uses_no_edge_but_the_runs_delegation_still_does() {
    let seed = 1905;
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let parent = work(&mut world);
    let mut key = world.call_key(1);
    assert_eq!(key.task, parent, "the work's agent is running");

    for (executor, asked, why) in [
        (AGENT, None, "a task without a recipe must be a leaf"),
        (PROCEDURE, None, "a task without a recipe must be a leaf"),
        (PROCEDURE, Some(START), "no such edge"),
    ] {
        let mut child = member(&world, executor, b"a run asks for room to delegate");
        child.recipe = asked.map(Box::from);
        child.authority.budget.spend = 1;
        let core::CallPart::DelegationRefused(problem) = delegate(&mut world, key, child) else {
            panic!("the run's delegate must pass its recipe check");
        };
        assert!(problem.words().ends_with(why.as_bytes()), "{problem:?}");
        key.completion += 1;
    }
    let mut leaf = member(&world, PROCEDURE, b"a run's leaf");
    leaf.authority.budget.spend = 1;
    leaf.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let core::CallPart::Delegated(leaves) = delegate(&mut world, key, leaf) else { panic!("the run can make a leaf") };
    let leaf = leaves[0].task;
    let row = live_row(&world, leaf);
    assert_eq!((row.work, row.recipe.as_deref(), row.application_delegate), (parent, None, false));

    let env = world.env();
    let seed = request_seed(
        world.domain.engine_mut(),
        &env.with(env.limits.engine),
        CONNECTOR,
        jig::procedures::SeedAsk::Repair { project: PROJECT },
    )
    .expect("task number for the application's delegate");
    let number = seed.number();
    let context = world.domain.core().tasks.delegation(parent).expect("work root's delegation context");
    let child = member(&world, PROCEDURE, b"the application's own delegate");
    let mut make = seed
        .delegate(parent, &context, CONNECTOR, CODE, child.spec, child.contract, Budgets::On)
        .expect("a funded delegate");
    let limits = world.env().limits.engine;
    assert_eq!(world.domain.core().check_make(&limits, &make), Ok(()));
    let jig::procedures::Up::MakeApplicationDelegate { reply, .. } = &mut make else { panic!("one seeded delegate") };
    *reply = None;
    world.send(root::Event::connector_up(CONNECTOR, jig::Up::Procedures(make)));
    let row = live_row(&world, number);
    assert_eq!((row.work, row.recipe.as_deref(), row.application_delegate), (parent, None, true));
    assert_eq!(row.executor(), PROCEDURE);
    assert_eq!(row.authority.delegation.depth + 1, context.authority.delegation.depth);
    assert_eq!(row.authority.delegation.kinds, context.authority.delegation.kinds);

    let mut child = member(&world, AGENT, b"a procedure's own child");
    child.authority.budget.spend = 1;
    let (step, connector, code, _) = *world.procedure_inputs.last().expect("the application's procedure is due");
    let decision = core::ProcedureStep {
        card: None,
        ops: Box::new([jig::ops::Op::Create { batch: jig::ops::Batch::Tasks(Box::new([child])) }]),
        ..core::ProcedureStep::new(core::StepEnd::Wait)
    };
    world.send(root::Event::connector_up(
        connector,
        jig::Up::Procedures(jig::procedures::Up::Step { task: number, step, code: u32::from(code), decision }),
    ));
    let [child] = *live_row(&world, number).delegates else { panic!("the procedure made its own child") };
    let row = live_row(&world, child);
    assert_eq!((row.work, row.recipe.as_deref()), (parent, None));
}

/// A spend of nothing is a refusal only with budgets on; with room, the spend is the same either way.
#[test]
fn a_delegate_with_nothing_left_is_funded_only_with_budgets_off() {
    let seed = 1906;
    let (configuration, limits) = jig_core_world::faults::plan_fixture(seed);
    let mut world = World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() });
    world.hold_procedures = true;
    let parent = work(&mut world);
    let context = world.domain.core().tasks.delegation(parent).expect("work root's delegation context");
    let mut spent = context.clone();
    spent.numbers.spent = spent.numbers.budget;
    spent.numbers.spent_below = 0;
    spent.numbers.reserved = 0;
    let mut roomy = context;
    roomy.numbers = tasks::Numbers { budget: 100, spent: 30, spent_below: 10, reserved: 10 };

    for (context, budgets, want) in [
        (&spent, Budgets::Off, Ok(0)),
        (&spent, Budgets::On, Err(tasks::Refusal::Funding)),
        (&roomy, Budgets::Off, Ok(50)),
        (&roomy, Budgets::On, Ok(50)),
    ] {
        let env = world.env();
        let mut seed = request_seed(
            world.domain.engine_mut(),
            &env.with(env.limits.engine),
            CONNECTOR,
            jig::procedures::SeedAsk::Repair { project: PROJECT },
        )
        .expect("task number for the application's delegate");
        seed.budget = 50;
        let child = member(&world, PROCEDURE, b"the application's own delegate");
        let made = seed.delegate(parent, context, CONNECTOR, CODE, child.spec, child.contract, budgets);
        let funded = made.map(|up| {
            let jig::procedures::Up::MakeApplicationDelegate { batch, .. } = up else { panic!("one seeded delegate") };
            batch[0].authority.budget.spend
        });
        assert_eq!(funded, want, "{budgets:?}");
    }
}

/// Exercise a connector's real keyed application part in the core world.
pub(super) fn party_part(world: &mut World, key: u8, revision: u64, op: jig::ops::Op) -> jig::ops::party::Outcome {
    let scope = jig::requests::ApplicationScope::Project(PROJECT);
    world.domain.stage_application_part(jig::requests::PartyIntent::one(scope, op));
    world.send(root::Event::Application {
        reply_to: ReplyTo::new(Token::new(u64::from(key))),
        sign_in: world.sign_in.expect("signed in"),
        key: [key; 16],
        scope,
        number: CONNECTOR,
        digest: [key; 32],
        value: jig_test_connector::ApplicationRequest {
            object: 1,
            revision,
            value: 1,
            release: Some(jig_test_connector::ApplicationRelease { task: 1, revision: 0, again: None }),
        },
        carried: None,
    });
    world.domain.take_application_part_answer().expect("connector's part was answered")
}

pub(super) fn party_recipe(name: &[u8], member: &jig::ops::party::Member) -> tasks::Recipe {
    use jig::ops::party::{Contract, TaskExecutor};
    let executor = match member.executor {
        TaskExecutor::Agent { charter } => tasks::RecipeExecutor::Agent(tasks::RecipeCharter::Deployment(charter)),
        TaskExecutor::Procedure { connector, code } => tasks::RecipeExecutor::Procedure { connector, code },
        other @ TaskExecutor::Person(_) => panic!("not an executor in these recipes: {other:?}"),
    };
    let Contract::Report { words } = member.contract else { panic!("report fixture") };
    tasks::Recipe {
        name: name.into(),
        template: tasks::RecipeTemplate {
            executor,
            contract: tasks::Contract::Report { words },
            flags: tasks::Flags {
                ended_by: match member.flags.ended_by {
                    jig::ops::party::EndedBy::Result => tasks::EndedBy::Result,
                    jig::ops::party::EndedBy::Requester => tasks::EndedBy::Requester,
                    other => panic!("not an ending in these recipes: {other:?}"),
                },
                conversation: member.flags.conversation,
                listed: member.flags.listed,
                retention: tasks::Retention::Kept,
            },
            label: member.label,
            shallower: 1,
            budget: tasks::TemplateBudget::Given,
            deadline: tasks::TemplateDeadline::Given,
            tracked: member.tracked,
            grace: None,
            llm: None,
            resources: Box::new([]),
            wake: None,
        },
        delegates: Box::new([]),
        gathers: None,
        kinds: Box::new([]),
        parameters: Box::new([]),
    }
}

pub(super) fn party_work(member: &mut jig::ops::party::Member, set: &[u8], recipes: Box<[tasks::Recipe]>) {
    member.recipe = Some(recipes[0].name.clone());
    member.recipes = Some(Box::new(tasks::Recipes {
        origin: None,
        name: set.into(),
        shown: Box::new([]),
        source: Box::new([]),
        revision: 1,
        parameters: Box::new([]),
        recipes,
    }));
}
