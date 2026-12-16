//! Application proposals keep a party root's recipes and resolve its budget at acceptance.
use jig_core_world::fixtures::{ask, live_row, member};
use jig_core_world::world::{Setup, World};
use jig_domain_authority as authority;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_profile::fixtures::{Creating, create_chat};
use skein_lib::{ReplyTo, Token};

const PROJECT: u32 = 1;
const SEED: u64 = 462;
const ROOT_RECIPE: &[u8] = b"gather";
const WORDS: &[u8] = b"Read the two reports";
const WAY: &[u8] = b"reports";
const SHOWN: &[u8] = b"Read reports";
const SOURCE: &[u8] = b"a work's method";
const REVISION: u64 = 41;
const GATHERING: tasks::Executor = tasks::Executor::Procedure { connector: core::RECURRING, code: core::GATHERING };

fn configuration(exhaust: bool) -> (root::Config, root::Limits) {
    // The proposer, the second chat, and room to make the gathering if funded.
    const TASKS: u32 = 3;
    let (mut config, mut limits) = jig_core_world::world::fixture(SEED, false);
    limits.engine.tasks.tasks = TASKS;
    limits.engine.tasks.project_tasks = TASKS;
    jig_core_world::peers::journal(&mut limits);
    let kinds: Box<[_]> = Box::new([authority::Executor::Charter(1), authority::Executor::Procedure(core::GATHERING)]);
    config.core.defaults.rules.ceiling.delegation.kinds.clone_from(&kinds);
    let project = &mut config.core.seed_projects[0].policy.policy;
    project.ceiling.delegation.kinds.clone_from(&kinds);
    let owner = &mut project.roles[0];
    owner.authority.delegation.kinds = kinds;
    // The world starts one chat at the role's cap. Leave two caps for the
    // restart story, or one for the second chat to exhaust.
    owner.period_spend = owner.authority.budget.spend * if exhaust { 2 } else { 3 };
    (config, limits)
}

fn world(exhaust: bool) -> World {
    let (config, limits) = configuration(exhaust);
    World::new(Setup { seed: SEED, configuration: Some(config), limits, ..Setup::default() })
}

fn gathering(world: &World, budget: tasks::TemplateBudget) -> core::Delegate {
    let mut member = member(world, GATHERING, WORDS);
    member.flags.ended_by = tasks::EndedBy::Requester;
    member.recipe = Some(ROOT_RECIPE.into());
    let template = tasks::RecipeTemplate {
        executor: tasks::RecipeExecutor::Procedure { connector: core::RECURRING, code: core::GATHERING },
        contract: member.contract.clone(),
        flags: member.flags,
        label: member.label,
        shallower: 1,
        budget,
        deadline: tasks::TemplateDeadline::None,
        tracked: None,
        grace: None,
        llm: None,
        resources: Box::new([]),
        wake: member.wake,
    };
    member.recipes = Some(Box::new(tasks::Recipes {
        origin: None,
        name: WAY.into(),
        shown: SHOWN.into(),
        source: SOURCE.into(),
        revision: REVISION,
        parameters: Box::new([]),
        recipes: Box::new([tasks::Recipe {
            name: ROOT_RECIPE.into(),
            template,
            delegates: Box::new([]),
            gathers: None,
            kinds: Box::new([]),
            parameters: Box::new([]),
        }]),
    }));
    if budget == tasks::TemplateBudget::Given {
        member.budget = people::Budget::AsAllowed { cap: None };
    }
    member
}

fn send(world: &mut World, member: core::Delegate) {
    world.send(world.run_act(
        world.call_key(1),
        ReplyTo::new(Token::new(9001)),
        ops::Op::Propose {
            proposed: ops::Proposed::Batch(ops::Batch::Tasks(Box::new([member]))),
            reason: WORDS.into(),
            as_holder: true,
        },
        None,
    ));
}

fn propose(world: &mut World, budget: tasks::TemplateBudget) -> (u64, u64, u64) {
    send(world, gathering(world, budget));
    let proposer = world.call_key(1).task;
    let row = live_row(world, proposer).proposal.as_ref().unwrap_or_else(|| panic!("proposal: {:?}", world.answers));
    let tasks::ProposalAction::Batch(batch) = &row.action else { panic!("one proposed batch") };
    (proposer, row.number, batch[0].number)
}

fn accept(world: &mut World, proposer: u64, proposal: u64) {
    ask(
        world,
        71,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::DecideProposal {
                proposer: people::Proposer::Task(proposer),
                proposal,
                decision: people::ProposalDecision::Accept,
                running: None,
            },
        ),
    );
}

#[test]
fn an_application_gathering_uses_its_accepters_pool_after_restart() {
    let mut world = world(false);
    let (proposer, proposal, task) = propose(&mut world, tasks::TemplateBudget::Given);
    let tasks::Party::Person(person) = live_row(&world, proposer).requester else { panic!("chat's person") };
    let (config, _) = configuration(false);
    // The test owner's pool exceeds the role's cap plus the chat's budget.
    let cap = config.core.seed_projects[0].policy.policy.roles[0].authority.budget.spend;
    world.restart_with(config);
    accept(&mut world, proposer, proposal);
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created {
            first: task,
            last: task,
            given: Some(people::Given { task, amount: cap }),
        }))
    );
    let live = live_row(&world, task);
    let funder = tasks::Funder::Pool { project: PROJECT, person, period: world.domain.core().period(PROJECT) };
    assert_eq!((live.requester, live.funder, live.numbers.budget), (tasks::Party::Person(person), funder, cap));
    assert_eq!((live.work, live.recipe.as_deref()), (task, Some(ROOT_RECIPE)));
    let held = world.domain.core().work(task).expect("retained work recipes");
    assert_eq!(
        (held.name.as_ref(), held.shown.as_ref(), held.source.as_ref(), held.revision),
        (WAY, SHOWN, SOURCE, REVISION)
    );
    assert_eq!(held.named(ROOT_RECIPE).expect("root recipe").template.budget, tasks::TemplateBudget::Given);
}

#[test]
fn an_application_gathering_takes_the_recipes_named_budget() {
    let mut world = world(false);
    let amount = world.domain.core().authority.rules().minimum_run_spend;
    let (proposer, proposal, task) = propose(&mut world, tasks::TemplateBudget::Amount(amount));
    accept(&mut world, proposer, proposal);
    assert_eq!(
        world.people_answers.last(),
        Some(&people::Reply::Outcome(people::Outcome::Created {
            first: task,
            last: task,
            given: Some(people::Given { task, amount }),
        }))
    );
    assert_eq!(live_row(&world, task).numbers.budget, amount);
}

#[test]
fn an_application_gathering_refuses_an_exhausted_accepter_pool() {
    let mut world = world(true);
    let (proposer, proposal, task) = propose(&mut world, tasks::TemplateBudget::Given);
    let (config, limits) = configuration(true);
    let creating = Creating::new(&config.core, limits.engine.tasks.tree_tasks);
    ask(&mut world, 70, create_chat(&creating, PROJECT, people::Role::Owner.number(), b"Next chat".as_slice().into()));
    accept(&mut world, proposer, proposal);
    jig_core_world::fixtures::refusal(
        &world,
        people::Refusal::Authority { lacking: people::Lack::Budget { needs: 1, left: 0 }, proposable: None },
    );
    assert!(world.domain.core().tasks.task(task).is_none());
    assert_eq!(live_row(&world, proposer).proposal.as_ref().expect("still pending").number, proposal);
}

#[test]
fn an_application_proposal_without_recipes_refuses_as_allowed() {
    let mut world = world(false);
    let mut member = gathering(&world, tasks::TemplateBudget::Given);
    member.recipe = None;
    member.recipes = None;
    send(&mut world, member);
    assert!(
        matches!(world.answers.last(), Some((_, _, core::CallPart::ProposalRefused(problem)))
        if problem.why == tasks::Refusal::AuthorityShape),
        "{:?}",
        world.answers
    );
}

#[test]
fn a_runs_propose_tool_refuses_an_as_allowed_batch() {
    let mut world = world(false);
    world.tool_call(b"propose", br#"{"action":"batch","reason":"Fund my report","batch":[{"executor":{"kind":"agent","charter":1},"spec":{"words":"A report"},"contract":{"kind":"report","words":128},"authority":{"tools":0,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":0},"notes":0},"budget":{"as_allowed":{}}}]}"#, true);
    let (_, answer) = world.host_answers.last().expect("propose tool answer");
    assert!(
        matches!(&answer.answer, core::SettledAnswer::Host { error: true, body }
        if skein_lib::bytes::find(body, b"authority shape").is_some()),
        "{answer:?}"
    );
}
