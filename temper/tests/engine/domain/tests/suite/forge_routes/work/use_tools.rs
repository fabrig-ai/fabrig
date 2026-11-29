//! Tool calls through the owned work record, the core's admission and the fake forge.
use super::*;
use engine::{ChangeAfter, ChangeBranch, ChangeCall, ChangeLanding, ChangeQuestions, Tool};
use temper_engine_domain::ways::RECIPE_CHANGE;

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
questions = "none"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;

fn worker(world: &mut World) {
    let mut event = protocol::hello_slots(CHANNEL, 8, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("worker hello")
    };
    let model = stock::box_model();
    hello.bounds = jig_test_profile::fixtures::bounds();
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = world.root.core().authority.rules().maximum_run_spend;
    hello.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    hello.bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    world.send(event);
}

fn assigned(world: &mut World, task: u64) -> engine::Assignment {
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
    let recipe =
        world.root.core().work(task).expect("the task is in a work").named(recipe).expect("the named recipe is kept");
    bytes_parameter(&recipe.parameters, RECIPE_CHANGE).into()
}

fn goal_tool(recipe: Option<&[u8]>, advisor: bool) -> Tool {
    Tool::Goal { words: WORDS.into(), recipe: recipe.map(Box::from), advisor, agree: false }
}

fn change(name: Option<&[u8]>) -> ChangeCall {
    ChangeCall { recipe: name.map(Box::from), ..ChangeCall::words(WORDS.into(), Some(b"org/repo".as_slice().into())) }
}

fn one_change(change: ChangeCall) -> Tool {
    Tool::Change { changes: Box::new([change]) }
}

fn delegated(world: &mut World, run: &engine::Assignment, number: u64, tool: Tool) -> u64 {
    let answer = world.scripted_call(run, number, tool);
    let engine::CallAnswer::Delegated(tasks) = answer else { panic!("{answer:?}") };
    assert_eq!(tasks.len(), 1);
    tasks[0].task
}

fn refused_tool(world: &mut World, run: &engine::Assignment, number: u64, tool: Tool, words: &[u8]) {
    let before = world.call_errors.len();
    let turn = live_task(world, run.task).turn + 1;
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
            return;
        }
    }
    panic!("no refusal; replies {:?}", world.answers);
}

fn nested() -> (World, engine::Assignment) {
    nested_with(NESTED, None)
}

fn nested_with(way: &[u8], deadline: Option<Wall>) -> (World, engine::Assignment) {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['nest']\n[default]\ngoal = 'nest'\n"),
            (b".temper/ways/nest.toml", way),
            (CHARTER, b"+++\nsettings = 'goal'\n+++\nRead the brief, then name the risk.\n"),
            (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nPlan and delegate.\n"),
            (b".temper/charters/implementer.md", CHARTER_WORDS),
        ],
    );
    worker(&mut world);
    let mut request = call(Command::Goal, None);
    request.values.budget = Some(tasks::TemplateBudget::Amount(190_000));
    request.values.deadline = deadline.map(WorkDeadline::At);
    let (parent, _, _) = started(start(&mut world, 151, request), b"nest");
    let parent = assigned(&mut world, parent);
    (world, parent)
}

fn milestone_goal() -> (World, u64, engine::Assignment) {
    let mut world = world();
    worker(&mut world);
    let mut request = call(Command::Milestone, Some(GATHER));
    request.values.budget = Some(tasks::TemplateBudget::Amount(200_000));
    let (milestone, _, _) = started(start(&mut world, 151, request), GATHER);
    let mut request = call(Command::Goal, None);
    request.milestone = Some(milestone);
    request.values.budget = Some(tasks::TemplateBudget::Amount(95_920));
    let (goal, _, _) = started(start(&mut world, 152, request), GATHER);
    let run = assigned(&mut world, goal);
    (world, milestone, run)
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
        let tasks::Executor::Procedure { connector, .. } = row.executor else { panic!("a change procedure") };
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
    let recipe = world.root.core().work(run.task).unwrap().named(b"inner").unwrap();
    assert_eq!((row.work, row.recipe.as_deref()), (run.task, Some(b"inner".as_slice())));
    assert_eq!(row.scope, Some(tasks::CharterRef::Project(b"careful".as_slice().into())));
    assert_eq!(row.executor, live_task(&world, run.task).executor);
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
    let context = world.root.core().tasks.delegation(advisor).unwrap();
    assert_eq!(context.authority.delegation.depth, 0);
    assert!(context.authority.delegation.kinds.is_empty());
    world.oracle_settle();
}

fn modelled_way() -> String {
    std::str::from_utf8(NESTED)
        .expect("the nested way fixture is UTF-8")
        .replace("holds = [\"branch\"]", "holds = [\"branch\"]\ngates = [\"lens\"]")
        .replace("questions = \"none\"", "questions = \"none\"\ngates = [\"lens\"]")
        .replace(
            "agent = \"implementer\"",
            "agent = { instructions = [\"implementer\"] }, settings = \"implementer\", model = \"gpt-6.1-sol\", effort = \"medium\"",
        )
        + "\n[tasks.lens]\nexecutor = { agent = 'careful', model = 'gpt-6.1-sol', effort = 'low' }\ncontract = 'verdict'\n"
}

fn model_at(effort: u8) -> tasks::LlmChoice {
    tasks::LlmChoice {
        main: tasks::ModelEffort { model: 0, effort: Some(effort), speed: None },
        later: None,
        account: None,
        subagents: Box::new([]),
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
        if row.scope.is_none() {
            assert_eq!(row.llm, None, "the floor's review does not take the way gate's choice");
            super::super::goal_landing::finish_run(
                world,
                &gate,
                tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"Approved".as_slice().into() },
            );
            continue;
        }
        assert_eq!(row.scope, Some(tasks::CharterRef::Project(b"careful".as_slice().into())));
        assert_eq!(row.llm, Some(model_at(0)));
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
        let (goal, base, recipe) = if into_parent {
            let child = delegated(&mut world, &run, 91, goal_tool(None, false));
            (assigned(&mut world, child), format!("temper/{}/g{}", run.task, run.task), b"inner".as_slice())
        } else {
            (run.clone(), String::from("main"), b"outer".as_slice())
        };
        let branch = format!("temper/{}/g{}", run.task, goal.task);
        let text = recipe_text(&world, goal.task, recipe);
        let head = world.run_push_edit(&goal, branch.as_bytes(), b"example", b"Edited", 2);
        super::super::goal_landing::status(&mut world, head, raw::Check::Passed);
        let at = world.assigned.len();
        super::super::goal_landing::finish_run(
            &mut world,
            &goal,
            tasks::TaskResult::Report { words: b"Done".as_slice().into() },
        );
        let closer = (0..BOUND)
            .find_map(|_| {
                world.tick();
                live_task(&world, goal.task).closer
            })
            .unwrap_or_else(|| {
                let row = live_task(&world, goal.task);
                panic!(
                    "closer: phase {:?}, flags {:?}, parked {:?}, depth {}, run acks {:?}",
                    row.phase, row.flags, row.parked_result, row.authority.delegation.depth, world.call_errors
                );
            });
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

#[test]
fn a_standing_role_uses_the_project_defaults_without_setting_values() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['deliver', 'give']\n[default]\ngoal = 'deliver'\nchange = 'give'\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/give.toml", GIVE),
            (b".temper/ways/deliver.toml", GOAL),
        ],
    );
    worker(&mut world);
    let role = role(&mut world);
    let grant = b"asks its person for what its grant doesn't give";
    refused_tool(&mut world, &role, 91, goal_tool(Some(b"goal"), false), grant);
    for (call, flags) in [
        (92, change(Some(b"change"))),
        (93, ChangeCall { producer: Some(1), ..change(None) }),
        (94, ChangeCall { questions: Some(ChangeQuestions::None), ..change(None) }),
        (95, ChangeCall { llm_present: true, ..change(None) }),
    ] {
        refused_tool(&mut world, &role, call, one_change(flags), grant);
    }
    for (call, tool, way) in
        [(96, goal_tool(None, false), b"deliver".as_slice()), (97, one_change(change(None)), b"give")]
    {
        let task = delegated(&mut world, &role, call, tool);
        assert_eq!(live_task(&world, task).requester, tasks::Party::Task(role.task));
        assert_eq!(live_task(&world, task).work, task);
        assert_eq!(world.root.core().work(task).unwrap().name.as_ref(), way);
    }
    world.oracle_settle();
}

fn role(world: &mut World) -> engine::Assignment {
    let people::Ask::Create { project, mut batch } = world.chat(PROJECT, b"Watch the project") else { panic!("chat") };
    batch[0].flags.ended_by = people::EndedBy::Standing;
    batch[0].flags.conversation = false;
    batch[0].tracked = None;
    batch[0].label = 3;
    batch[0].budget = people::Budget::AsAllowed { cap: Some(190_000) };
    assigned_chat(world, 151, people::Ask::Create { project, batch })
}

#[test]
fn recipe_names_are_refused_outside_a_work() {
    let mut world = world();
    worker(&mut world);
    let role = role(&mut world);
    refused_tool(&mut world, &role, 91, one_change(change(Some(b"change"))), b"no work with a way");
    refused_tool(&mut world, &role, 92, goal_tool(Some(b"goal"), false), b"no work with a way");
    for (call, tool) in [(93, goal_tool(None, false)), (94, one_change(change(None)))] {
        let task = delegated(&mut world, &role, call, tool);
        assert_eq!(live_task(&world, task).requester, tasks::Party::Task(role.task));
        assert!(world.root.core().work(task).is_none());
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
        assert_eq!(row.llm, Some(expected));
        assert_eq!(
            row.scope,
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
    let producer = world.root.core().charter_named(b"reviewer").unwrap();
    let choice = |model| tasks::LlmChoice {
        main: tasks::ModelEffort { model, effort: Some(0), speed: None },
        later: None,
        account: None,
        subagents: Box::new([]),
    };
    let task = delegated(
        &mut world,
        &run,
        91,
        one_change(ChangeCall {
            producer: Some(producer),
            questions: Some(ChangeQuestions::Up),
            llm: engine::ChangeLlm { producer: Some(choice(1)), review: Some(choice(0)) },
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
    assert!(skein_lib::bytes::find(notice, b"Ignored producer llm: model 1").is_some(), "{notice:?}");
    world.oracle_settle();
}
