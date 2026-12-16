//! Tool calls through the owned work record, the core's admission and the fake forge.
use super::*;
use engine::{ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, RoleWork, Tool, WorkApproval, WorkFreshness};
use jig_domain_core::test_access;
use temper_engine_domain::ways::RECIPE_CHANGE;

#[path = "use_tools/branch_base.rs"]
mod branch_base;
#[path = "use_tools/briefs.rs"]
mod briefs;
#[path = "use_tools/milestones.rs"]
mod milestones;
#[path = "use_tools/role_control.rs"]
mod role_control;
#[path = "use_tools/start.rs"]
mod start_tool;

const CHANNEL: Token = Token::new(7);
const WORDS: &[u8] = b"Change the first example";
const GATHER: &[u8] = b"milestone";
const NESTED: &[u8] = br#"
headline = "Nested goals"
start = "outer"
[tasks.outer]
executor = { agent = "goal" }
tracked = true
holds = ["branch"]
delegates = { inner = { at_most = 1 }, change = {}, other = {} }
[tasks.inner]
executor = { agent = "careful" }
tracked = true
holds = ["branch"]
into = "parent"
[tasks.change]
executor = "change"
into = "parent"
producer = "build"
[tasks.other]
executor = "change"
into = "base"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

pub(crate) fn worker(world: &mut World) {
    let mut event = protocol::hello_slots(CHANNEL, 8, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello")
    };
    let model = stock::box_model();
    hello.bounds = jig_test_profile::fixtures::bounds();
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    hello.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    world.send(event);
}

pub(crate) fn assigned(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some(run) = world.assigned.iter().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("task {task} was not assigned: {:?}", live_task(world, task).phase);
}

fn bytes_parameter(parameters: &[tasks::Parameter], number: u32) -> &[u8] {
    parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name, value } if *name == number => Some(value.as_ref()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("parameter {number} absent: {parameters:?}"))
}

fn no_parameter(parameters: &[tasks::Parameter], number: u32) {
    assert!(
        parameters.iter().all(|parameter| match parameter {
            tasks::Parameter::Bytes { name, .. }
            | tasks::Parameter::Number { name, .. }
            | tasks::Parameter::Resource { name, .. } => *name != number,
        }),
        "parameter {number} present: {parameters:?}"
    );
}

fn recipe_text(world: &World, task: u64, recipe: &[u8]) -> Box<[u8]> {
    let recipe = test_access::core(world.root.test_engine())
        .work(task)
        .expect("the task is in a work")
        .named(recipe)
        .expect("the named recipe is kept");
    bytes_parameter(&recipe.parameters, RECIPE_CHANGE).into()
}

fn goal_tool(recipe: Option<&[u8]>, advisor: bool) -> Tool {
    Tool::Goal {
        work: engine::RoleWork::default(),
        words: WORDS.into(),
        recipe: recipe.map(Box::from),
        advisor,
        agree: false,
    }
}

#[test]
fn goal_can_start_an_advisor_with_nothing_to_share_when_budgets_are_off() {
    let (mut world, run) = crate::forge_routes::change_tool::short_running_goal();
    let tool = goal_tool(None, true);
    let answer = world.scripted_call(&run, 93, tool.clone());
    assert!(
        matches!(answer, engine::CallAnswer::DelegationRefused(ref problem) if problem.why == tasks::Refusal::Funding),
        "{answer:?}"
    );

    crate::forge_routes::budgets_off(&mut world, 94);
    let task = delegated(&mut world, &run, 95, tool);
    let row = live_task(&world, task);
    assert_eq!(row.requester, tasks::Party::Task(run.task));
    assert_eq!(row.numbers.budget, 0);
    world.close();
}

fn change(name: Option<&[u8]>) -> ChangeCall {
    ChangeCall { recipe: name.map(Box::from), ..ChangeCall::words(WORDS.into(), Some(b"org/repo".as_slice().into())) }
}

fn one_change(change: ChangeCall) -> Tool {
    Tool::Change { changes: Box::new([change]) }
}

pub(crate) fn delegated(world: &mut World, run: &engine::Assignment, number: u64, tool: Tool) -> u64 {
    let answer = world.scripted_call(run, number, tool);
    let engine::CallAnswer::Delegated(tasks) = answer else { panic!("{answer:?}") };
    assert_eq!(tasks.len(), 1);
    tasks[0].task
}

pub(crate) fn refused_tool(world: &mut World, run: &engine::Assignment, number: u64, tool: Tool, words: &[u8]) {
    let before = world.call_errors.len();
    let delegates = live_task(world, run.task).delegates.clone();
    let turn = live_task(world, run.task).turn() + 1;
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        number,
        engine::Call { completion: turn, position: 1, tool },
    );
    world.send(event);
    for _ in 0..BOUND {
        world.tick();
        if let Some(error) = world.call_errors.get(before) {
            assert!(skein_lib::bytes::find(&error.text, words).is_some(), "{:?}", String::from_utf8_lossy(&error.text));
            assert_eq!(live_task(world, run.task).delegates, delegates, "the call made no tasks");
            return;
        }
    }
    panic!("call {number} did not refuse; replies {:?}", world.answers);
}

fn nested() -> (World, engine::Assignment) {
    nested_with(NESTED, None)
}

fn nested_with(way: &[u8], deadline: Option<Wall>) -> (World, engine::Assignment) {
    let mut world = nested_world(unadopted(), way);
    worker(&mut world);
    let parent = start_outer(&mut world, deadline);
    let parent = assigned(&mut world, parent);
    (world, parent)
}

fn nested_world(world: World, way: &[u8]) -> World {
    method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['nest']\n[default]\ngoal = 'nest'\n"),
            (b".temper/ways/nest.toml", way),
            (CHARTER, b"+++\nsettings = 'goal'\n+++\nRead the brief, then name the risk.\n"),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
            (b".temper/charters/implementer.md", CHARTER_WORDS),
        ],
    )
}

fn start_outer(world: &mut World, deadline: Option<Wall>) -> u64 {
    let mut request = call(None);
    request.values.budget = Some(tasks::TemplateBudget::Amount(190_000));
    request.values.deadline = deadline.map(WorkDeadline::At);
    let (parent, _, _) = started(start(world, 151, request), b"nest");
    parent
}

fn milestone_goal() -> (World, u64, engine::Assignment) {
    let mut world = world();
    worker(&mut world);
    let mut request = call(Some(GATHER));
    request.values.budget = Some(tasks::TemplateBudget::Amount(200_000));
    let (milestone, _, _) = started(start(&mut world, 151, request), GATHER);
    let mut request = call(None);
    request.into = Some(milestone);
    request.values.budget = Some(tasks::TemplateBudget::Amount(148_632));
    let (goal, _, _) = started(start(&mut world, 152, request), GATHER);
    let run = assigned(&mut world, goal);
    (world, milestone, run)
}

pub(in crate::forge_routes) fn milestone_goal_with_relay() -> (World, u64, engine::Assignment, u64) {
    let (mut world, milestone, goal) = milestone_goal();
    let change = delegated(&mut world, &goal, 91, one_change(change(None)));
    (world, milestone, goal, change)
}

#[test]
fn a_milestone_goal_refuses_a_goal_without_an_agent_edge() {
    let (mut world, _, run) = milestone_goal();
    let before = world.root.deployment().tasks;
    refused_tool(
        &mut world,
        &run,
        91,
        goal_tool(Some(b"build"), false),
        b"in way `milestone`, name one of the recipes this task can start: none",
    );
    world.oracle_settle();
    assert_eq!(world.root.deployment().tasks, before, "the refused goal allocates no task");
}

#[test]
fn a_milestone_goal_changes_by_its_only_change_recipe() {
    let (mut world, milestone, run) = milestone_goal();
    let goal = run.task;
    let branch = format!("temper/{milestone}/g{goal}");
    let text = recipe_text(&world, goal, b"change");
    let first = ChangeCall { name: Some(b"first".as_slice().into()), ..change(None) };
    let second = ChangeCall { after: Box::new([ChangeAfter::Name(b"first".as_slice().into())]), ..change(None) };
    let answer = world.scripted_call(&run, 91, Tool::Change { changes: Box::new([first, second]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("{answer:?}") };
    assert_eq!(made.len(), 2);
    let home = world.root.project_temper_revision(PROJECT).unwrap().home;
    for made in &made {
        let row = live_task(&world, made.task);
        assert_eq!((row.work, row.recipe.as_deref()), (milestone, Some(b"change".as_slice())));
        let parameters = &row.spec.parameters;
        assert_eq!(row.spec.words.as_ref(), WORDS);
        assert_eq!(bytes_parameter(parameters, forge_top::WAY_CHANGE), text.as_ref());
        assert_eq!(bytes_parameter(parameters, 2), branch.as_bytes());
        let tasks::Executor::Procedure { connector, .. } = row.executor() else { panic!("a change procedure") };
        assert!(parameters.contains(&tasks::Parameter::Resource {
            name: 1,
            connector,
            resource: forge_top::tag(home.forge, home.repository),
        }));
        no_parameter(parameters, 11);
        no_parameter(parameters, 14);
    }
    assert_eq!(live_task(&world, made[1].task).dependencies.as_ref(), &[made[0].task]);
    world.oracle_settle();
}

#[test]
fn way_tools_refuse_recipe_deadlines_past_their_parent() {
    // Both the inner goal and the change into its parent ask for five minutes.
    let way =
        std::str::from_utf8(NESTED).unwrap().replace("into = \"parent\"\n", "into = \"parent\"\ndeadline = 300\n");
    let (mut world, run) = nested_with(way.as_bytes(), Some(CEILING));
    let before = world.root.deployment().tasks;
    let first_call = Time::from_nanos(EARLIER.as_nanos());
    for (number, recipe, tool, at, asked) in [
        (91, "inner", goal_tool(Some(b"inner"), false), first_call, "1970-01-01T00:05:30Z"),
        (
            92,
            "change",
            one_change(change(Some(b"change"))),
            first_call.saturating_add(Duration::from_secs(1)),
            "1970-01-01T00:05:31Z",
        ),
    ] {
        world.advance_to(at);
        let parent = run.task;
        let words = format!(
            "deadline: way `nest`'s `{recipe}` asks {asked}, later than 1970-01-01T00:02:00Z, when task {parent} ends; its recipe's deadline must end by then"
        );
        refused_tool(&mut world, &run, number, tool, words.as_bytes());
        assert_eq!(world.root.deployment().tasks, before, "the refused tool call makes no task");
    }
    world.oracle_settle();
}

#[test]
fn a_change_in_a_way_selects_an_edge_and_cannot_choose_another_branch() {
    let (mut world, run) = nested();
    let text = recipe_text(&world, run.task, b"other");
    refused_tool(
        &mut world,
        &run,
        92,
        one_change(change(None)),
        b"in way `nest`, name one of the recipes this task can start: change, other",
    );
    refused_tool(
        &mut world,
        &run,
        93,
        one_change(ChangeCall {
            landing: Some(ChangeLanding::Branch(b"another".as_slice().into())),
            ..change(Some(b"other"))
        }),
        b"the recipe decides where",
    );
    refused_tool(
        &mut world,
        &run,
        94,
        one_change(ChangeCall { branch: Some(ChangeBranch::Mine), ..change(Some(b"other")) }),
        b"closer lands its held branch",
    );
    let tip = world.fake.branch(b"org/repo", b"main").expect("base tip");
    let commit = translate::commit(tip);
    let task =
        delegated(&mut world, &run, 95, one_change(ChangeCall { merge: Some(commit), ..change(Some(b"other")) }));
    let row = live_task(&world, task);
    assert_eq!(row.recipe.as_deref(), Some(b"other".as_slice()));
    assert_eq!(bytes_parameter(&row.spec.parameters, forge_top::WAY_CHANGE), text.as_ref());
    assert_eq!(bytes_parameter(&row.spec.parameters, 2), b"main");
    assert_eq!(bytes_parameter(&row.spec.parameters, 16), forge_top::commit_text(&commit).as_ref());
    world.oracle_settle();
}

#[test]
fn a_way_goal_uses_its_edge_and_an_advisor_is_a_leaf() {
    let (mut world, run) = nested();
    let child = delegated(&mut world, &run, 91, goal_tool(Some(b"inner"), false));
    let row = live_task(&world, child);
    let recipe = test_access::core(world.root.test_engine()).work(run.task).unwrap().named(b"inner").unwrap();
    assert_eq!((row.work, row.recipe.as_deref()), (run.task, Some(b"inner".as_slice())));
    assert_eq!(row.scope().cloned(), Some(tasks::CharterRef::Project(b"careful".as_slice().into())));
    assert_eq!(row.executor(), live_task(&world, run.task).executor());
    assert_eq!(
        (&row.contract, row.flags, row.label),
        (&recipe.template.contract, recipe.template.flags, recipe.template.label)
    );
    assert_eq!(row.spec.words.as_ref(), WORDS);
    let child_run = assigned(&mut world, child);
    let branch = format!("temper/{}/g{child}", run.task);
    assert!(world.fake.branch(b"org/repo", branch.as_bytes()).is_some(), "the recipe supplies the branch holding");
    refused_tool(
        &mut world,
        &child_run,
        92,
        one_change(change(None)),
        b"in way `nest`, name one of the recipes this task can start: none",
    );
    let response = world.scripted_call(&run, 93, goal_tool(None, false));
    let engine::CallAnswer::DelegationRefused(problem) = response else { panic!("{response:?}") };
    let words = problem.recipe.expect("jig reports the exhausted edge");
    assert!(skein_lib::bytes::find(&words, b"inner").is_some());
    assert!(skein_lib::bytes::find(&words, b"at_most").is_some(), "{}", String::from_utf8_lossy(&words));
    let advisor = delegated(&mut world, &run, 94, goal_tool(None, true));
    let row = live_task(&world, advisor);
    assert_eq!((row.work, row.recipe.as_deref()), (run.task, None));
    assert_eq!(row.flags, tasks::Flags::PLAIN);
    let context = test_access::core(world.root.test_engine()).tasks.delegation(advisor).unwrap();
    assert_eq!(context.authority.delegation.depth, 0);
    assert!(context.authority.delegation.kinds.is_empty());
    world.oracle_settle();
}

fn modelled_way() -> String {
    std::str::from_utf8(NESTED)
        .expect("the nested way fixture is UTF-8")
        .replace("holds = [\"branch\"]", "holds = [\"branch\"]\ngates = [\"lens\"]")
        .replace("into = \"base\"", "into = \"base\"\ngates = [\"lens\"]")
        .replace(
            "agent = \"implementer\"",
            "agent = { instructions = [\"implementer\"] }, settings = \"implementer\", model = \"gpt-6.1-sol\", effort = \"medium\"",
        )
        + "\n[tasks.lens]\nexecutor = { agent = 'careful', model = 'gpt-6.1-sol', effort = 'low' }\ncontract = 'verdict'\n"
}

fn model_at(effort: u8) -> tasks::LlmChoice {
    tasks::LlmChoice {
        main: Some(tasks::ModelEffort { model: 0, effort: Some(effort), speed: None }),
        later: None,
        account: None,
        subagents: Some(Box::new([])),
    }
}

fn assert_lens(world: &mut World, change: u64, mut at: usize) {
    for _ in 0..BOUND {
        let Some(gate) = world.assigned.get(at).cloned() else {
            world.tick();
            continue;
        };
        at += 1;
        let row = live_task(world, gate.task);
        if row.requester != tasks::Party::Task(change) || !matches!(row.contract, tasks::Contract::Verdict { .. }) {
            continue;
        }
        if row.scope().is_none() {
            assert_eq!(row.llm(), None, "the floor's review does not take the way gate's choice");
            super::super::goal_landing::finish_run(
                world,
                &gate,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 1,
                    fields: Box::new([]),
                    words: b"Approved".as_slice().into(),
                },
            );
            continue;
        }
        assert_eq!(row.scope().cloned(), Some(tasks::CharterRef::Project(b"careful".as_slice().into())));
        assert_eq!(row.llm().cloned(), Some(model_at(0)));
        return;
    }
    let row = super::super::light_rules::change_row(world, change);
    panic!("no way gate assigned: {:?}", row.change.state);
}

#[test]
fn a_recipe_closer_lands_the_held_branch_at_its_recipe_destination() {
    let way = modelled_way();
    for into_parent in [true, false] {
        let (mut world, run) = nested_with(way.as_bytes(), None);
        let parent = format!("temper/{}/g{}", run.task, run.task);
        let main = world.fake.branch(b"org/repo", b"main").expect("the adopted base");
        assert_eq!(world.fake.branch(b"org/repo", parent.as_bytes()), Some(main));
        let (goal, base, recipe, base_tip) = if into_parent {
            let tip = world.run_push_edit(&run, parent.as_bytes(), b"plan", b"Parent design", 2);
            assert_ne!(tip, main);
            let child = delegated(&mut world, &run, 91, goal_tool(None, false));
            (assigned(&mut world, child), parent, b"inner".as_slice(), tip)
        } else {
            (run.clone(), String::from("main"), b"outer".as_slice(), main)
        };
        let branch = format!("temper/{}/g{}", run.task, goal.task);
        assert_eq!(world.fake.branch(b"org/repo", branch.as_bytes()), Some(base_tip));
        let text = recipe_text(&world, goal.task, recipe);
        let head = world.run_push_edit(&goal, branch.as_bytes(), b"example", b"Edited", 2);
        super::super::goal_landing::status(&mut world, head, raw::Check::Passed);
        let at = world.assigned.len();
        let closer = finish_nested_goal(&mut world, &goal);
        let landing = super::super::goal_closer::wait_landing(&mut world, closer);
        let row = live_task(&world, landing);
        assert_eq!(bytes_parameter(&row.spec.parameters, 2), base.as_bytes());
        assert_eq!(bytes_parameter(&row.spec.parameters, 3), branch.as_bytes());
        assert_eq!(bytes_parameter(&row.spec.parameters, forge_top::WAY_CHANGE), text.as_ref());
        no_parameter(&row.spec.parameters, 11);
        no_parameter(&row.spec.parameters, 14);
        assert_lens(&mut world, landing, at);
        world.oracle_settle();
    }
}

fn finish_nested_goal(world: &mut World, goal: &engine::Assignment) -> u64 {
    super::super::goal_landing::finish_run(
        world,
        goal,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() },
    );
    for _ in 0..BOUND {
        world.tick();
        if let Some(closer) = live_task(world, goal.task).closer {
            return closer;
        }
    }
    let row = live_task(world, goal.task);
    panic!(
        "closer: phase {:?}, flags {:?}, parked {:?}, depth {}, run acks {:?}",
        row.phase,
        row.flags,
        row.parked_result(),
        row.authority.delegation.depth,
        world.call_errors
    )
}

#[test]
fn a_standing_role_uses_the_project_defaults_without_setting_values() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['give', 'deliver']\ndefault = 'deliver'\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/give.toml", GIVE),
            (b".temper/ways/deliver.toml", GOAL),
        ],
    );
    worker(&mut world);
    let role = role(&mut world);
    role_refused(&mut world, &role, 91, goal_tool(Some(b"goal"), false), b"use way");
    for (call, flags, member) in [
        (92, change(Some(b"change")), b"use way".as_slice()),
        (93, ChangeCall { producer: Some(1), ..change(None) }, b"producer: the grant"),
        (95, ChangeCall { llm_present: true, ..change(None) }, b"llm: the grant"),
    ] {
        role_refused(&mut world, &role, call, one_change(flags), member);
    }
    for (call, tool) in
        [(96, goal_tool(None, false)), (97, one_change(ChangeCall::words(b"Read the project".as_slice().into(), None)))]
    {
        let task = delegated(&mut world, &role, call, tool);
        assert_role_work(&world, role.task, task, b"deliver");
    }
    world.oracle_settle();
}

pub(in crate::forge_routes) fn plain_chat(world: &mut World, key: u8, words: &[u8]) -> engine::Assignment {
    use jig_domain_contract::ops::{Batch, Op};

    let chat = world.chat(PROJECT, words);
    let Some(Op::Create { batch: Batch::People(mut batch) }) = chat.ops.into_boxed().into_iter().next() else {
        panic!("chat creation fixture")
    };
    let charter = test_access::core(world.root.test_engine()).charter_named(b"chat").expect("stock chat");
    batch[0].executor = people::TaskExecutor::Agent { charter };
    let ask = jig_domain_people::PartyIntent::one(chat.scope, Op::Create { batch: Batch::People(batch) });
    assigned_chat(world, key, ask)
}

pub(in crate::forge_routes) fn role(world: &mut World) -> engine::Assignment {
    role_with(world, 151, 190_000, b"Watch the project")
}

fn role_with(world: &mut World, key: u8, budget: u64, words: &[u8]) -> engine::Assignment {
    let charter = test_access::core(world.root.test_engine()).charter_named(b"standing-role").expect("stock role");
    assigned_chat(world, key, world.standing(PROJECT, charter, budget, words))
}

fn role_refused(world: &mut World, role: &engine::Assignment, call: u64, tool: Tool, words: &[u8]) {
    refused_tool(world, role, call, tool, words);
    let text = &world.call_errors.last().expect("role refusal").text;
    assert!(skein_lib::bytes::find(text, b"the standing role asks its person").is_some(), "{text:?}");
}

fn named_way(way: &[u8]) -> RoleWork {
    RoleWork { way: Some(way.into()), ..RoleWork::default() }
}

fn role_goal(work: RoleWork) -> Tool {
    Tool::Goal { words: WORDS.into(), work, recipe: None, advisor: false, agree: false }
}

fn role_change(work: RoleWork) -> Tool {
    one_change(ChangeCall { work, ..change(None) })
}

const SHIP_FILE: &[u8] = b".temper/ways/ship.toml";
const SHIP: &[u8] = br"headline = 'Ship after review'
start = 'ship'
takes = ['diff']
[tasks.ship]
executor = 'change'
producer = 'handed'
into = 'base'
gates = ['review']
[tasks.review]
executor = { agent = 'reviewer' }
contract = 'verdict'
";
const REVIEWER_FILE: &[u8] = b".temper/charters/reviewer.md";
const REVIEWER_CHARTER: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the written change.\n";

fn granted_world(default: &[u8]) -> World {
    let stock =
        temper_protocol_temper_dir::stock_ways().iter().find(|way| way.name == b"change").expect("stock change way");
    let offers = skein_lib::bytes::concat(&[
        b"offer = ['change', 'land', 'ship', 'deliver', 'fast', 'grind', 'gather', 'goal']\ndefault = '",
        default,
        b"'\n",
    ]);
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, &offers),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/implementer.md", CHARTER_WORDS),
            (REVIEWER_FILE, REVIEWER_CHARTER),
            (copies::EXIT_FILE, copies::LAND_AT_ONCE),
            (SHIP_FILE, SHIP),
            (b".temper/ways/change.toml", stock.text),
            (b".temper/ways/fast.toml", GIVE),
            (b".temper/ways/deliver.toml", GOAL),
            (b".temper/ways/grind.toml", GOAL),
            (b".temper/ways/goal.toml", GOAL),
            (b".temper/ways/gather.toml", super::GATHER),
        ],
    );
    worker(&mut world);
    world
}

pub(in crate::forge_routes) fn assert_role_work(world: &World, role: u64, task: u64, name: &[u8]) {
    let row = live_task(world, task);
    assert_eq!((row.requester, row.work), (tasks::Party::Task(role), task));
    let work = test_access::core(world.root.test_engine()).work(task).expect("a way's retained recipes");
    assert_eq!(work.name.as_ref(), name);
    assert!(row.recipe.as_deref().and_then(|name| work.named(name)).is_some());
}

#[test]
fn a_role_starts_its_granted_change_goal_and_default() {
    let mut world = granted_world(b"grind");
    let role =
        role_with(&mut world, 151, 190_000, b"Watch the project\n\nWays: land, absent, ship, fast, gather, deliver\n");
    let start_default = Tool::Start {
        batch: Box::new([engine::StartCall { wake_mark: false, call: change(None), advisor: None, agree: None }]),
    };
    for (call, tool, name) in [
        (91, role_change(named_way(b"fast")), b"fast".as_slice()),
        (92, role_goal(named_way(b"deliver")), b"deliver"),
        (93, start_default, b"fast"),
        (94, one_change(change(None)), b"fast"),
        (95, goal_tool(None, false), b"fast"),
    ] {
        let task = delegated(&mut world, &role, call, tool);
        assert_role_work(&world, role.task, task, name);
        let tasks::Party::Person(person) = live_task(&world, role.task).requester else { panic!("the role's person") };
        let path = world.work_path(task, person, None);
        if name == b"fast" {
            let path = path.expect("a role's change has the work's path");
            assert_eq!(path.stops[1].opens, engine::ways::Opens::Recipe(b"change".as_slice().into()));
        } else {
            assert!(path.is_none(), "the role's goal has recipes but lands nothing");
        }
        let work = test_access::core(world.root.test_engine()).work(task).unwrap();
        assert_eq!(work.revision, world.root.project_temper_revision(PROJECT).unwrap().number);
        assert!(work.source.starts_with(b"org/repo at "));
    }
    world.oracle_settle();
}

#[test]
fn role_start_refusals_name_the_grant_before_checking_the_way() {
    let mut world = granted_world(b"change");
    let bad = role_with(&mut world, 151, 25_000, b"Watch\n\nWays: missing\nMay tighten: llm\n");
    role_refused(&mut world, &bad, 91, role_change(named_way(b"missing")), b"line 4: `May tighten:` names `llm`");
    let none = role_with(&mut world, 152, 25_000, b"Watch");
    let value = RoleWork { ci: Some(true), ..named_way(b"fast") };
    role_refused(&mut world, &none, 92, role_change(value.clone()), b"way: this standing role has no grant");
    let role =
        role_with(&mut world, 153, 25_000, b"Watch\n\nWays: fast, deliver, missing, gather\nMay set: producer\n");
    role_refused(&mut world, &role, 93, role_change(value), b"ci: the grant does not give this value");
    role_refused(
        &mut world,
        &role,
        94,
        role_change(named_way(b"change")),
        b"way `change` is not in the grant; granted ways: fast, deliver, missing, gather;",
    );
    role_refused(&mut world, &role, 96, role_change(named_way(b"missing")), b"way `missing` isn't offered");
    role_refused(
        &mut world,
        &role,
        97,
        one_change(ChangeCall { producer: Some(1), work: named_way(b"deliver"), ..change(None) }),
        b"producer: way `deliver` starts with an agent; only a change takes a producer",
    );
    world.oracle_settle();
}

#[test]
fn a_role_can_set_change_options_and_only_tighten_its_base_rule() {
    let mut world = method_world(
        unadopted(),
        &[
            (
                WAY_FILE,
                b"offer = ['fast', 'protected']\n[defaults]\nquestions = 'up'\nlanding = { base = { ci = false } }\n",
            ),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/fast.toml", GIVE),
            (
                b".temper/ways/protected.toml",
                br"
headline = 'Protected change'
start = 'change'
[tasks.change]
executor = 'change'
producer = 'build'
landing = { ci = true, approvals = [{role = 'owner', people = 1}] }
[tasks.build]
executor = { agent = 'careful' }
contract = 'change'
",
            ),
        ],
    );
    worker(&mut world);
    let role = role_with(
        &mut world,
        151,
        190_000,
        b"Watch\n\nWays: fast, protected\nMay set: llm, producer\nMay tighten: ci, approvals\n",
    );
    for (call, work, why) in [
        (91, RoleWork { ci: Some(false), ..named_way(b"protected") }, b"ci: false would loosen true".as_slice()),
        (
            92,
            RoleWork { approvals: Some(Box::new([])), ..named_way(b"protected") },
            b"approvals: owner would get 0 clean but the layers below require 1 clean",
        ),
    ] {
        role_refused(&mut world, &role, call, role_change(work), why);
    }
    let producer = test_access::core(world.root.test_engine()).charter_named(b"reviewer").unwrap();
    let approval = WorkApproval { role: 0, people: 1, freshness: WorkFreshness::Clean };
    let work = RoleWork { ci: Some(true), approvals: Some(Box::new([approval])), ..named_way(b"fast") };
    let task = delegated(
        &mut world,
        &role,
        93,
        one_change(ChangeCall {
            work,
            producer: Some(producer),
            llm: engine::ChangeLlm { producer: Some(llm_choice(1)), review: Some(llm_choice(0)) },
            ..change(None)
        }),
    );
    assert_role_work(&world, role.task, task, b"fast");
    let parameters = &live_task(&world, task).spec.parameters;
    let recorded = temper_protocol_temper_dir::read_change(bytes_parameter(parameters, forge_top::WAY_CHANGE)).unwrap();
    assert!(recorded.landing.ci);
    assert_eq!(recorded.landing.approvals.as_ref(), &[approval]);
    assert_eq!(recorded.producer.unwrap().name.as_ref(), b"reviewer");
    assert_eq!(recorded.questions, temper_protocol_temper_dir::Questions::Up);
    assert_eq!(bytes_parameter(parameters, 11), b";;0.0");
    let notice = world.call_notices.last().expect("the tool said it ignored a model");
    assert!(skein_lib::bytes::find(notice, b"Ignored producer llm: model 1").is_some(), "{notice:?}");
    world.oracle_settle();
}

#[test]
fn a_qualified_roles_named_and_unnamed_changes_both_keep_stock_recipes() {
    let mut world = world();
    worker(&mut world);
    let role = role_with(&mut world, 151, 190_000, b"Watch\n\nWays: change\nMay set: producer, llm\n");
    let stock = delegated(&mut world, &role, 91, role_change(named_way(b"change")));
    assert_role_work(&world, role.task, stock, b"change");
    let producer = test_access::core(world.root.test_engine()).charter_named(b"reviewer").unwrap();
    let default = delegated(
        &mut world,
        &role,
        92,
        one_change(ChangeCall {
            producer: Some(producer),
            questions_ignored: true,
            llm: engine::ChangeLlm { producer: None, review: Some(llm_choice(0)) },
            ..change(None)
        }),
    );
    assert_role_work(&world, role.task, default, b"change");
    let parameters = &live_task(&world, default).spec.parameters;
    let recorded = temper_protocol_temper_dir::read_change(bytes_parameter(parameters, forge_top::WAY_CHANGE)).unwrap();
    assert_eq!(recorded.producer.unwrap().name.as_ref(), b"reviewer");
    assert_eq!(bytes_parameter(parameters, 11), b";;0.0");
    assert_eq!(questions::row(&world, default).questions.route, questions::row(&world, stock).questions.route);
    assert_eq!(world.call_notices.last().expect("role notice").as_ref(), b"Ignored questions: questions always go up.");
    world.oracle_settle();
}

#[test]
fn a_goal_in_a_way_cannot_supply_a_roles_start_members() {
    let (mut world, run) = nested();
    for (i, work, member) in [
        (0, named_way(b"nested"), b"way: ".as_slice()),
        (1, RoleWork { ci: Some(false), ..RoleWork::default() }, b"ci: "),
        (2, RoleWork { up_to_date: Some(true), ..RoleWork::default() }, b"up_to_date: "),
        (3, RoleWork { approvals: Some(Box::new([])), ..RoleWork::default() }, b"approvals: "),
    ] {
        for (call, tool) in [(91 + i * 2, role_change(work.clone())), (92 + i * 2, role_goal(work))] {
            refused_tool(
                &mut world,
                &run,
                call,
                tool,
                &skein_lib::bytes::concat(&[member, b"a standing role starts a way"]),
            );
        }
    }
    world.oracle_settle();
}

fn llm_choice(model: u8) -> tasks::LlmChoice {
    tasks::LlmChoice {
        main: Some(tasks::ModelEffort { model, effort: Some(0), speed: None }),
        later: None,
        account: None,
        subagents: Some(Box::new([])),
    }
}

#[test]
fn a_roles_kept_tools_refuse_recipes_and_start_its_default_way() {
    let mut world = world();
    worker(&mut world);
    let role = role(&mut world);
    let refusal = b"recipe: a standing role is in no work; omit recipe and use way";
    role_refused(&mut world, &role, 91, one_change(change(Some(b"change"))), refusal);
    role_refused(&mut world, &role, 92, goal_tool(Some(b"goal"), false), refusal);
    for (call, tool) in [(93, goal_tool(None, false)), (94, one_change(change(None)))] {
        let task = delegated(&mut world, &role, call, tool);
        assert_role_work(&world, role.task, task, b"change");
    }
    world.oracle_settle();
}

#[test]
fn a_change_tool_uses_way_agent_models_and_can_replace_the_producer() {
    let way = modelled_way();
    for (requested, expected) in [(None, model_at(1)), (Some(model_at(4)), model_at(4))] {
        let (mut world, run) = nested_with(way.as_bytes(), None);
        let change = delegated(
            &mut world,
            &run,
            91,
            one_change(ChangeCall {
                llm: engine::ChangeLlm { producer: requested, review: None },
                ..change(Some(b"other"))
            }),
        );
        let producer = super::super::reviews::producer_for(&mut world, change);
        let row = live_task(&world, producer.task);
        assert_eq!(row.llm().cloned(), Some(expected));
        assert_eq!(
            row.scope().cloned(),
            Some(tasks::CharterRef::Composed { way: b"nest".as_slice().into(), recipe: b"build".as_slice().into() })
        );
        let at = world.assigned.len();
        super::super::ways::produce(&mut world, change, &producer, &[(b"example", b"Edited")], raw::Check::Passed);
        assert_lens(&mut world, change, at);
        world.oracle_settle();
    }
}

#[test]
fn a_way_change_applies_tool_values_and_reports_an_unsupported_model() {
    let (mut world, run) = nested();
    let producer = test_access::core(world.root.test_engine()).charter_named(b"reviewer").unwrap();
    let task = delegated(
        &mut world,
        &run,
        91,
        one_change(ChangeCall {
            producer: Some(producer),
            questions_ignored: true,
            llm: engine::ChangeLlm { producer: Some(llm_choice(1)), review: Some(llm_choice(0)) },
            ..change(Some(b"other"))
        }),
    );
    let row = live_task(&world, task);
    let change_text = bytes_parameter(&row.spec.parameters, forge_top::WAY_CHANGE);
    let change_text = std::str::from_utf8(change_text).unwrap();
    assert!(change_text.contains("questions = \"up\""), "{change_text}");
    assert!(change_text.contains("[producer]\ncharter = \"reviewer\""), "{change_text}");
    assert_eq!(bytes_parameter(&row.spec.parameters, 11), b";;0.0");
    no_parameter(&row.spec.parameters, 14);
    let notice = world.call_notices.last().expect("the tool said it ignored a model");
    assert_eq!(
        notice.as_ref(),
        b"Ignored questions: questions always go up.\nIgnored producer llm: model 1 is not offered by its charter or authority.",
    );
    world.oracle_settle();
}
