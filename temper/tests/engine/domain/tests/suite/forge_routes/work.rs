//! A work's start and move take the home tree, the core's admission and the keyed answer together.
use super::*;
use engine::{Application, ApplicationAnswer, StartChat, StartWork, WorkWaysState};
use forge_top::{ApplicationOutcome, WorkOutcome};
use jig_domain_core as core;
use jig_domain_core::test_access;
use skein_lib::Wall;
use temper_client_protocol_wire::v1::{self as wire, Record as _};
use temper_engine_domain::ways::{WORK_LANDING, WorkDeadline};
use temper_engine_domain_world::starting::{adopted, application, publish, put_files, refused, send_application};
pub(crate) use temper_engine_domain_world::starting::{
    begin_chat, call, exact_refusal, method_world, start, started, unadopted, unadopted_with, ways, world,
};
use temper_protocol_temper_dir as method;

const PROJECT: u32 = 1;
const WAY_FILE: &[u8] = b".temper/ways.toml";
pub(super) const CHARTER: &[u8] = b".temper/charters/careful.md";
pub(super) const CHARTER_WORDS: &[u8] = b"+++\nsettings = 'implementer'\n+++\nRead the brief, then name the risk.\n";
const OFFER: &[u8] = b"offer = ['talk', 'give', 'grind', 'deliver', 'gather']\ndefault = 'deliver'\n";
const TALK: &[u8] = b"headline = 'Talk it through'\nline = 'Ask about the code.'\nstart = 'talk'\n[tasks.talk]\nexecutor = { agent = 'careful' }\nconversation = true\n";
const GIVE: &[u8] = b"headline = 'Give it'\nstart = 'change'\n[tasks.change]\nexecutor = 'change'\ninto = 'base'\nproducer = 'build'\n[tasks.build]\nexecutor = { agent = 'careful' }\ncontract = 'change'\n";
const GOAL_FILE: &str =
    "headline = 'Get it done'\nstart = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const GOAL: &[u8] = GOAL_FILE.as_bytes();
pub(super) const GATHER: &[u8] = b"headline = 'Bring the pieces together'\nstart = 'milestone'\n[tasks.milestone]\nexecutor = 'gathering'\ngathers = 'goal'\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
const BOUND: u64 = 256;
const SHARE_WAY: &[u8] = b"share-batch";
const SHARE_RECIPE_PRIORITY: u32 = 5;
const SHARING: &[u8] = br"headline = 'Share a landing'
start = 'change'
[tasks.change]
executor = 'change'
producer = 'build'
gates = []
priority = 5
share = { with = ['share-batch'], at_most = 2 }
[tasks.build]
executor = { agent = 'careful' }
contract = 'change'
";

const METHOD: &[(&[u8], &[u8])] = &[
    (WAY_FILE, OFFER),
    (CHARTER, CHARTER_WORDS),
    (b".temper/ways/talk.toml", TALK),
    (b".temper/ways/give.toml", GIVE),
    (b".temper/ways/grind.toml", GOAL),
    (b".temper/ways/deliver.toml", GOAL),
    (b".temper/ways/gather.toml", GATHER),
];

pub(super) fn installed() -> World {
    method_world(unadopted(), METHOD)
}

pub(super) fn sharing_method(mut world: World) -> World {
    const METHOD_FILE_BYTES: u32 = 2048; // The adopted method files exceed the tiny forge fixture's content bound.
    world.fake_env.limits.limits.content_bytes = METHOD_FILE_BYTES;
    method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['talk', 'share-batch']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/talk.toml", TALK),
            (b".temper/ways/share-batch.toml", SHARING),
        ],
    )
}

#[track_caller]
fn assert_work_shown(world: &mut World, task: u64, way: &[u8], shown: &[u8]) {
    let core::reads::Answer::Document(document) = world.party_read(core::reads::Read::Task { task }) else {
        panic!("read task {task}")
    };
    let core::documents::Document::Task(row) = *document else { panic!("task page for {task}") };
    let recipes = row.recipes.expect("work root's recipes");
    assert_eq!((recipes.name.as_ref(), recipes.shown.as_ref()), (way, shown));
}

#[test]
fn ways_preview_model_drops_before_any_work_starts() {
    const OFFERS: &[u8] = b"offer = ['give', 'clean']
[defaults.gates]
base = ['review']
[tasks.review]
executor = { agent = 'review', model = 'extra' }
contract = 'verdict'
";
    const GIVE_WITH_MODELS: &[u8] = b"headline = 'Give it'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'careful', model = 'no-such' }
contract = 'change'
[tasks.check]
executor = { agent = { instructions = ['review'] }, settings = 'implementer', model = 'extra', effort = 'absurd', speed = 'warp' }
";
    const CLEAN: &[u8] = b"headline = 'Get it done'
start = 'build'
[tasks.build]
executor = { agent = 'careful', model = 'extra' }
";
    let mut defaults = goal_branch::stock_defaults();
    let reviewer = defaults.charters.iter_mut().find(|charter| charter.name.as_deref() == Some(b"reviewer")).unwrap();
    reviewer.rest = false;
    let mut world = method_world(
        unadopted_with(&defaults).with_producer_model(b"extra"),
        &[
            (WAY_FILE, OFFERS),
            (CHARTER, CHARTER_WORDS),
            (b".temper/charters/review.md", b"+++\nsettings = 'reviewer'\n+++\nReview it.\n"),
            (b".temper/ways/give.toml", GIVE_WITH_MODELS),
            (b".temper/ways/clean.toml", CLEAN),
        ],
    );
    let revision = world.root.project_temper_revision(PROJECT).expect("adopted method").number;
    let read = ways(&mut world);
    assert!(matches!(read.state, WorkWaysState::Own { revision: listed, .. } if listed == revision));
    assert_eq!(read.offered.iter().map(|way| way.name.as_ref()).collect::<Vec<_>>(), [b"give".as_slice(), b"clean"]);
    let dropped = [
        b"build: model no-such: the deployment holds no such model".as_slice(),
        b"check: effort absurd: model extra declares no such effort; speed warp: model extra declares no such speed",
    ];
    let gates = [b"review: model extra: charter reviewer's settings offer no such model".as_slice()];
    assert_eq!(read.offered[0].ignored.iter().map(Box::as_ref).collect::<Vec<_>>(), dropped);
    assert!(read.offered[1].ignored.is_empty());
    assert_eq!(read.ignored.iter().map(Box::as_ref).collect::<Vec<_>>(), gates);

    let bytes = temper_engine_service_vocabulary::family::forge_read(
        engine::ForgeReadAnswer::Ways(Box::new(read)),
        b"",
        &wire::CEILINGS,
    )
    .expect("the Way read fits the wire");
    let answer = wire::Ways::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&bytes)).expect("the wire Ways");
    assert_eq!(answer.ignored.as_slice().iter().map(Box::as_ref).collect::<Vec<_>>(), gates);
    assert_eq!(answer.offered.as_slice()[0].ignored.as_slice().iter().map(Box::as_ref).collect::<Vec<_>>(), dropped);
    assert!(answer.offered.as_slice()[1].ignored.is_empty());
    world.close();
}

#[test]
fn a_landed_long_way_line_reaches_the_ways_wire_cut() {
    let way = format!("line = '{}'\n{GOAL_FILE}", "x".repeat(300));
    let mut world = method_world(
        unadopted(),
        &[(WAY_FILE, b"offer = ['grind']"), (CHARTER, CHARTER_WORDS), (b".temper/ways/grind.toml", way.as_bytes())],
    );
    let read = ways(&mut world);
    let encoded = temper_engine_service_vocabulary::family::forge_read(
        engine::ForgeReadAnswer::Ways(Box::new(read)),
        b"",
        &wire::CEILINGS,
    )
    .expect("the Ways answer fits the wire");
    let answer = wire::Ways::decode(&wire::CEILINGS, &mut skein_lib::Reader::new(&encoded)).expect("the wire Ways");
    let [offered] = answer.offered.as_slice() else { panic!("expected one offered way: {answer:?}") };
    assert_eq!(offered.name.as_ref(), b"grind");
    assert_eq!(offered.line.as_deref(), Some(format!("{}…", "x".repeat(157)).as_bytes()));
    world.close();
}

#[test]
fn ways_preview_bounds_lines_at_utf8_boundaries() {
    const RECIPES: usize = 8;
    const CEILING: usize = 480;
    let glyphs = "界".repeat(40);
    let sub_agents = (0..RECIPES).map(|i| format!("{{ model = '{i}{glyphs}' }}")).collect::<Vec<_>>().join(", ");
    let mut way = format!(
        "headline = 'Long names'\nstart = 'lengthy'\n[tasks.lengthy.executor]\nagent = 'careful'\nsub_agents = [{sub_agents}]\n"
    );
    let mut offers = "offer = ['many']\n".to_owned();
    for i in 0..RECIPES {
        write!(
            offers,
            "[tasks.gate{i}]\nexecutor = {{ agent = 'careful', model = 'no-such' }}\ncontract = 'verdict'\n"
        )
        .unwrap();
        if i > 0 {
            write!(way, "[tasks.extra{i}]\nexecutor = {{ agent = 'careful', model = 'no-such' }}\n").unwrap();
        }
    }
    let mut world = method_world(
        unadopted(),
        &[(WAY_FILE, offers.as_bytes()), (CHARTER, CHARTER_WORDS), (b".temper/ways/many.toml", way.as_bytes())],
    );
    let read = ways(&mut world);
    let [many] = read.offered.as_ref() else { panic!("expected one offered way: {read:?}") };
    assert_eq!(read.ignored.len(), RECIPES);
    assert_eq!(many.ignored.len(), RECIPES);
    let line = std::str::from_utf8(&many.ignored[0]).expect("a truncated line is still UTF-8");
    // Byte 477 would end inside the third sub-agent's next ideograph.
    let expected = format!(
        "lengthy: sub-agent model 0{glyphs}: the deployment holds no such model; \
         sub-agent model 1{glyphs}: the deployment holds no such model; sub-agent model 2{}…",
        "界".repeat(33),
    );
    assert_eq!(line, expected);
    assert_eq!(line.len(), CEILING - 2);
    assert!(
        wire::Ways::encoded_bound(&wire::CEILINGS).unwrap()
            <= u64::from(jig_client_protocol_wire::v44::CEILINGS.owned_record),
        "even 64 offers with all ignored lines must fit the enclosing read"
    );
    world.close();
}

#[test]
fn work_starts_take_the_named_recipe_the_default_or_the_first_non_landing_way() {
    let mut world = installed();
    let revision = world.root.project_temper_revision(PROJECT).expect("adopted method").number;
    let own = ways(&mut world);
    let WorkWaysState::Own { revision: listed, source } = own.state else { panic!("{own:?}") };
    assert_eq!(listed, revision);
    assert!(source.starts_with(b"org/repo at "));
    let mut gather = 0;
    for (key, executor, name, recipe) in [
        (152, b"change".as_slice(), b"give".as_slice(), b"change".as_slice()),
        (153, b"agent", b"grind", b"goal"),
        (154, b"gathering", b"gather", b"milestone"),
    ] {
        let mut request = call(Some(name));
        if executor == b"gathering" {
            request.values.budget = Some(tasks::TemplateBudget::Amount(400));
        }
        if executor == b"agent" {
            request.llm = Some(engine::WorkLlm {
                model: Some(b"not-offered".as_slice().into()),
                effort: None,
                speed: None,
                account: None,
            });
        }
        let (task, at, ignored) = started(start(&mut world, key, request), name);
        let row = live_task(&world, task);
        assert!(matches!(row.requester, tasks::Party::Person(_)));
        assert_eq!((row.work, row.recipe.as_deref()), (task, Some(recipe)));
        assert_eq!(at, source);
        let work = test_access::core(world.root.test_engine()).work(task).unwrap();
        assert_eq!((work.revision, work.name.as_ref()), (listed, name));
        let offer = own.offered.iter().find(|way| way.name.as_ref() == name).unwrap();
        assert_eq!(offer.start.as_deref(), Some(executor));
        assert!(!offer.default);
        if executor == b"agent" {
            assert_eq!(row.scope().cloned(), Some(tasks::CharterRef::Project(b"careful".as_slice().into())));
            assert_eq!(
                ignored.as_ref(),
                [Box::from(b"--model not-offered: charter implementer's settings offer no such model".as_slice())]
            );
            let tasks::Executor::Agent { charter } = row.executor() else { panic!("goal doesn't name an agent") };
            assert_eq!(row.llm(), None, "the unsupported choice is not on the task");
            assert_eq!(
                test_access::core(world.root.test_engine()).charter_of(task).policy.model.name,
                test_access::core(world.root.test_engine()).charter(charter).unwrap().policy.model.name,
                "the task takes its settings charter's default"
            );
        } else {
            assert!(ignored.is_empty());
        }
        if executor == b"gathering" {
            gather = task;
        }
    }
    assert_eq!(own.offered[0].headline.as_ref(), b"Talk it through");
    assert_eq!(own.offered[0].line.as_deref(), Some(b"Ask about the code.".as_slice()));
    started(start(&mut world, 155, call(None)), b"deliver");
    assert_eq!((own.offered[0].start.as_deref(), own.offered[0].default), (Some(b"agent".as_slice()), false));
    let mut new_goal = call(None);
    new_goal.into = Some(gather);
    let (goal, _, _) = started(start(&mut world, 157, new_goal), b"gather");
    let row = live_task(&world, goal);
    assert_eq!((row.work, row.recipe.as_deref()), (gather, Some(b"goal".as_slice())));
    assert!(live_task(&world, gather).delegates.contains(&goal));
    assert_eq!(row.requester, tasks::Party::Task(gather));
    refused(application(&mut world, 159, 159, Application::MoveWork { task: goal }), "only the work's requester");
    // This story judges the admission, while the move story below judges key replay.
    world.oracle_settle();
}

const SECOND: &[u8] = b"second-sol";
const HIGH: u8 = 2;
const MEDIUM: u8 = 1;
const LOW: u8 = 0;

fn model_world(resumes: bool, models: authority::Models) -> World {
    let mut defaults = goal_branch::stock_defaults();
    let charter = defaults.charters.iter_mut().find(|charter| charter.number == 2).expect("implementer");
    charter.policy.resume = resumes;
    charter.policy.tools.0 |= core::ToolFamilies::JIG.control.0;
    let goal = defaults.charters.iter_mut().find(|charter| charter.number == 5).expect("goal charter");
    goal.rest = false;
    let policy = &mut defaults.policies.get_mut(&1).expect("stock policy").policy;
    for role in &mut policy.roles {
        role.authority.models = models;
    }
    unadopted_with(&defaults).with_producer_model(SECOND)
}

fn modeled(world: World, charter: &[u8], executor: &str) -> World {
    let goal = GOAL_FILE.replace("{ agent = 'careful' }", executor);
    method_world(
        world,
        &[(WAY_FILE, b"offer = ['modeled']\n"), (CHARTER, charter), (b".temper/ways/modeled.toml", goal.as_bytes())],
    )
}

fn main_model(model: u8, effort: u8, speed: Option<&[u8]>) -> tasks::ModelEffort {
    tasks::ModelEffort {
        model,
        effort: Some(effort),
        speed: speed.map(|speed| skein_lib::Name::from_checked(speed).expect("fixture speed")),
    }
}

fn main_choice(main: tasks::ModelEffort) -> tasks::LlmChoice {
    tasks::LlmChoice { account: None, main: Some(main), subagents: None, later: None }
}

#[test]
fn a_way_start_layers_its_flags_over_the_recipe_models() {
    let mut world = modeled(
        model_world(false, authority::Models::ALL),
        CHARTER_WORDS,
        "{ agent = 'careful', model = 'second-sol', effort = 'medium', speed = 'standard', sub_agents = [{ model = 'gpt-6.1-sol', effort = 'low' }], later = { model = 'second-sol', effort = 'high' } }",
    );
    let recipe = tasks::LlmChoice {
        account: None,
        main: Some(main_model(1, MEDIUM, Some(b"standard"))),
        subagents: Some(Box::new([main_model(0, LOW, None)])),
        later: Some(tasks::LlmLater { main: Some(main_model(1, HIGH, None)), subagents: None }),
    };
    let whole = tasks::LlmChoice { subagents: Some(Box::new([])), ..main_choice(main_model(0, LOW, None)) };
    for (key, model, effort, speed, expected, notices) in [
        (151, None, None, None, recipe.clone(), &[][..]),
        (
            152,
            Some("gpt-6.1-sol"),
            None,
            None,
            tasks::LlmChoice { main: Some(main_model(0, HIGH, None)), ..recipe.clone() },
            &[],
        ),
        (
            153,
            None,
            Some("low"),
            None,
            tasks::LlmChoice { main: Some(main_model(1, LOW, Some(b"standard"))), ..recipe.clone() },
            &[],
        ),
        (
            154,
            Some("not-offered"),
            None,
            None,
            recipe.clone(),
            &["--model not-offered: charter implementer's settings offer no such model"][..],
        ),
        (
            155,
            Some("gpt-6.1-sol"),
            None,
            Some("standard"),
            tasks::LlmChoice { main: Some(main_model(0, HIGH, Some(b"standard"))), ..recipe.clone() },
            &[],
        ),
        (
            156,
            None,
            Some("not-offered"),
            Some("not-offered"),
            recipe,
            &[
                "--effort not-offered: charter implementer's settings offer no such effort",
                "--speed not-offered: charter implementer's settings offer no such speed",
            ][..],
        ),
        (157, None, None, None, whole.clone(), &[]),
    ] {
        let mut request = call(Some(b"modeled"));
        request.values.budget = Some(tasks::TemplateBudget::Amount(60));
        if key == 157 {
            request.values.llm = Some(whole.clone());
        } else if model.is_some() || effort.is_some() || speed.is_some() {
            request.llm = Some(engine::WorkLlm {
                model: model.map(|name| Box::from(name.as_bytes())),
                effort: effort.map(|name| Box::from(name.as_bytes())),
                speed: speed.map(|name| Box::from(name.as_bytes())),
                account: None,
            });
        }
        let (task, _, ignored) = started(start(&mut world, key, request), b"modeled");
        assert_eq!(
            ignored.iter().map(Box::as_ref).collect::<Vec<_>>(),
            notices.iter().map(|line| line.as_bytes()).collect::<Vec<_>>()
        );
        assert_eq!(live_task(&world, task).llm(), Some(&expected), "start {key}");
    }
    world.oracle_settle();
}

#[test]
fn a_way_start_naming_only_sub_agents_leaves_its_main_to_the_charter() {
    let mut world = modeled(
        model_world(false, authority::Models::ALL),
        CHARTER_WORDS,
        "{ agent = 'careful', sub_agents = [{ model = 'second-sol', effort = 'low' }] }",
    );
    let (task, _, ignored) = started(start(&mut world, 151, call(Some(b"modeled"))), b"modeled");
    assert!(ignored.is_empty(), "{ignored:?}");
    assert_eq!(
        live_task(&world, task).llm(),
        Some(&tasks::LlmChoice {
            account: None,
            main: None,
            subagents: Some(Box::new([main_model(1, LOW, None)])),
            later: None,
        })
    );
    let core::reads::Answer::Document(document) = world.party_read(core::reads::Read::Task { task }) else {
        panic!("read task {task}");
    };
    let core::documents::Document::Task(row) = *document else { panic!("task page for {task}") };
    let models = row.llm.expect("the charter's main and the recipe's sub-agent").first;
    assert_eq!(models.main.model, 0);
    assert!(models.charter_main);
    assert!(!models.charter_subagents);
    assert_eq!(models.subagents.iter().map(|model| model.model).collect::<Vec<_>>(), [1]);
    world.oracle_settle();
}

#[test]
fn a_way_start_silently_drops_only_unusable_recipe_parts() {
    for (executor, charter, models, expected) in [
        (
            "{ agent = 'careful', model = 'not-in-the-catalogue', effort = 'medium' }",
            CHARTER_WORDS,
            authority::Models::ALL,
            None,
        ),
        (
            "{ agent = 'careful', model = 'second-sol', effort = 'medium' }",
            CHARTER_WORDS,
            authority::Models::Named(1),
            None,
        ),
        (
            "{ agent = 'careful', model = 'second-sol', effort = 'medium', later = { model = 'gpt-6.1-sol' } }",
            CHARTER_WORDS,
            authority::Models::ALL,
            Some(main_choice(main_model(1, MEDIUM, None))),
        ),
        (
            "{ agent = 'careful', model = 'gpt-6.1-sol', effort = 'medium', sub_agents = [{ model = 'second-sol' }] }",
            b"+++\nsettings = 'goal'\n+++\nRead the brief.\n".as_slice(),
            authority::Models::ALL,
            Some(main_choice(main_model(0, MEDIUM, None))),
        ),
    ] {
        let mut world = modeled(model_world(true, models), charter, executor);
        let (task, _, ignored) = started(start(&mut world, 151, call(Some(b"modeled"))), b"modeled");
        assert!(ignored.is_empty(), "{executor}: {ignored:?}");
        assert_eq!(live_task(&world, task).llm().cloned(), expected, "{executor}");
        world.oracle_settle();
    }
}

#[test]
fn later_goals_take_models_from_their_delegates_and_gathers_records() {
    const DELEGATES: &[u8] = br#"headline = "Start with a delegate"
start = "goal"
[tasks.goal]
executor = { agent = "careful" }
tracked = true
delegates = { child = {} }
[tasks.child]
executor = { agent = "careful", model = "second-sol", effort = "low" }
"#;
    let gather = std::str::from_utf8(GATHER)
        .unwrap()
        .replace("{ agent = 'careful' }", "{ agent = 'careful', model = 'second-sol', effort = 'medium' }");
    let mut world = method_world(
        model_world(true, authority::Models::ALL),
        &[
            (WAY_FILE, b"offer = ['delegate', 'gather']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/delegate.toml", DELEGATES),
            (b".temper/ways/gather.toml", gather.as_bytes()),
        ],
    );
    let mut milestone = call(Some(b"gather"));
    milestone.values.budget = Some(tasks::TemplateBudget::Amount(200));
    let (parent, _, _) = started(start(&mut world, 151, milestone), b"gather");
    let mut goal = call(None);
    goal.into = Some(parent);
    let (task, _, ignored) = started(start(&mut world, 152, goal), b"gather");
    assert!(ignored.is_empty());
    let row = live_task(&world, task);
    assert_eq!((row.work, row.recipe.as_deref()), (parent, Some(b"goal".as_slice())));
    assert_eq!(row.llm().cloned(), Some(main_choice(main_model(1, MEDIUM, None))));

    let mut goal = call(Some(b"delegate"));
    // Fund the caller's live run and leave two run budgets to split with its child.
    let run_spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    goal.values.budget = Some(tasks::TemplateBudget::Amount(3 * run_spend));
    let (parent, _, _) = started(start(&mut world, 153, goal), b"delegate");
    let channel = Token::new(7);
    host_work(&mut world, channel);
    for _ in 0..BOUND {
        if world.assigned.iter().any(|run| run.task == parent) {
            break;
        }
        world.tick();
    }
    let run = world
        .assigned
        .iter()
        .find(|run| run.task == parent)
        .unwrap_or_else(|| panic!("root's goal was not assigned: {:?}", live_task(&world, parent).phase));
    let event = world.protocol.call(
        channel,
        run.task,
        run.attempt,
        154,
        engine::Call {
            completion: 1,
            position: 1,
            tool: engine::Tool::Goal {
                work: engine::RoleWork::default(),
                recipe: Some(b"child".as_slice().into()),
                agree: false,
                advisor: false,
                words: b"Inspect before work".as_slice().into(),
            },
        },
    );
    world.send(event);
    world.until(Until::Ready);
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else {
        panic!("goal tool's answer: {:?}", world.answers)
    };
    assert_eq!(made.len(), 1);
    let row = live_task(&world, made[0].task);
    assert_eq!((row.work, row.recipe.as_deref()), (parent, Some(b"child".as_slice())));
    assert_eq!(row.llm().cloned(), Some(main_choice(main_model(1, LOW, None))));
    world.close();
}

fn prerequisite(world: &mut World, key: u8) -> u64 {
    const OWNER: u64 = 1; // The first person in the world, signed in by adoption.
    // A person can report or fail a prerequisite without provisioning an agent run.
    let intent = adoption_chat(world);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("creation fixture")
    };
    let member = &mut batch[0];
    member.executor = people::TaskExecutor::Person(people::PersonAddress::Person(OWNER));
    member.contract = people::Contract::Report { words: jig_domain_tasks::REPORT_FLOOR };
    member.flags = people::Flags::PLAIN;
    member.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let outcome = milestones::ask(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    );
    let people::Outcome::Created { first, .. } = outcome else { panic!("prerequisite refused: {outcome:?}") };
    first
}

fn end_dependency(world: &mut World, key: u8, task: u64, result: people::PersonResult) {
    let revision = live_task(world, task).revisions.person;
    let outcome = milestones::ask(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::AnswerPerson { task, revision, result },
        ),
    );
    assert_eq!(outcome, people::Outcome::PersonAnswered { task });
}

#[test]
fn work_starts_keep_after_order_once_and_wait_only_on_live_tasks() {
    let mut world = installed();
    let live = prerequisite(&mut world, 151);
    let done = prerequisite(&mut world, 152);
    end_dependency(&mut world, 153, done, people::PersonResult::Report { words: b"Done".as_slice().into() });
    let mut request = call(None);
    request.after = Box::new([done, live, done]);
    let (task, _, _) = started(start(&mut world, 154, request), b"deliver");
    let row = live_task(&world, task);
    assert_eq!(row.dependencies.as_ref(), &[done, live]);
    assert_eq!(row.waiting_on.as_ref(), &[live]);
    assert_eq!(row.phase, tasks::Phase::Waiting);
}

#[test]
fn work_starts_return_jigs_words_for_ended_dependencies() {
    let mut world = installed();
    let failed = prerequisite(&mut world, 151);
    end_dependency(&mut world, 152, failed, people::PersonResult::Failure { reason: b"No report".as_slice().into() });
    let cancelled = prerequisite(&mut world, 153);
    cancel_task(&mut world, cancelled);
    for (key, dependency, ending) in [(154, failed, "failed"), (155, cancelled, "was cancelled")] {
        let mut request = call(None);
        request.after = Box::new([dependency]);
        let words = format!("dependency T{dependency} {ending}").into_bytes().into_boxed_slice();
        assert_eq!(start(&mut world, key, request), ApplicationAnswer::Work(WorkOutcome::Refused { words }));
    }
}

// These walls are in the simulated world's time, not the clock of the runner.
const CEILING: Wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());
const EARLIER: Wall = Wall::from_nanos(Duration::from_secs(30).as_nanos());
const ROLE_CEILING: Wall = Wall::from_nanos(Duration::from_secs(1_796_083_200).as_nanos()); // 2026-12-01T00:00:00Z
const RECIPE_SPAN: Duration = Duration::from_secs(60);

fn bounded_defaults(ceiling: Wall) -> core::settings::Defaults {
    let mut defaults = goal_branch::stock_defaults();
    let policy = &mut defaults.policies.get_mut(&1).expect("stock policy").policy;
    for role in &mut policy.roles {
        role.authority.budget.deadline = Some(ceiling);
    }
    defaults
}

fn goal_with_span(world: World) -> World {
    let deliver = [GOAL, b"deadline = 60\n"].concat();
    method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['deliver', 'talk']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/deliver.toml", &deliver),
            (b".temper/ways/talk.toml", TALK),
        ],
    )
}

#[test]
fn a_way_start_uses_the_projects_goal_deadline_and_priority() {
    let mut defaults = bounded_defaults(CEILING);
    let span = Duration::from_secs(60);
    for inherited in [true, false] {
        if !inherited {
            defaults.policies.get_mut(&1).expect("stock policy").templates = Box::new([people::TemplateOverride {
                template: 2,
                executor: None,
                budget: None,
                deadline: Some(people::TemplateDeadline::Span(span)),
                priority: Some(3),
            }]);
        }
        let mut world = method_world(unadopted_with(&defaults), METHOD);
        let (task, _, _) = started(start(&mut world, 151, call(None)), b"deliver");
        let row = live_task(&world, task);
        let (deadline, priority) =
            if inherited { (CEILING, 1) } else { (Wall::from_nanos(row.created_at.as_nanos() + span.as_nanos()), 3) };
        assert_eq!((row.authority.budget.deadline, row.tracked), (Some(deadline), Some(priority)));
        world.close();
    }
}

#[test]
fn work_starts_take_the_requested_absolute_or_no_deadline() {
    let mut world = goal_with_span(unadopted());
    let span = Duration::from_secs(30);
    for (key, deadline, wall, from_creation) in [
        (151, WorkDeadline::At(CEILING), Some(CEILING), None),
        (152, WorkDeadline::None, None, None),
        (153, WorkDeadline::Span(span), None, Some(span)),
        (154, WorkDeadline::Named, None, None),
    ] {
        let mut request = call(None);
        request.values.deadline = Some(deadline);
        let (task, _, _) = started(start(&mut world, key, request), b"deliver");
        let row = live_task(&world, task);
        let expected =
            wall.or_else(|| from_creation.map(|span| Wall::from_nanos(row.created_at.as_nanos() + span.as_nanos())));
        assert_eq!(row.authority.budget.deadline, expected, "{deadline:?}");
    }
}

#[test]
fn way_starts_refuse_late_or_missing_deadlines() {
    let mut world = goal_with_span(unadopted_with(&bounded_defaults(ROLE_CEILING)));
    let mut goal = call(None);
    goal.values.deadline =
        Some(WorkDeadline::At(Wall::from_nanos(ROLE_CEILING.as_nanos() + Duration::from_secs(1).as_nanos())));
    let mut missing = call(None);
    missing.values.deadline = Some(WorkDeadline::None);
    let before = world.root.deployment().tasks;
    for (key, request, asks) in [
        (151, goal, "way `deliver`'s `goal` asks 2026-12-01T00:00:01Z"),
        (152, missing, "way `deliver`'s `goal` asks no deadline"),
    ] {
        let words = format!(
            "deadline: {asks}, later than 2026-12-01T00:00:00Z, the latest your role allows; start it with --deadline no later than that"
        );
        assert_eq!(
            start(&mut world, key, request),
            ApplicationAnswer::Work(WorkOutcome::Refused { words: words.into_bytes().into_boxed_slice() })
        );
        assert_eq!(world.root.deployment().tasks, before, "the refused start makes no task");
    }
}

#[test]
fn way_starts_keep_deadlines_at_or_within_the_bound() {
    let mut world = goal_with_span(unadopted_with(&bounded_defaults(ROLE_CEILING)));
    for (key, wall) in [(151, Some(ROLE_CEILING)), (152, None)] {
        let mut request = call(None);
        request.values.deadline = wall.map(WorkDeadline::At);
        let (task, _, _) = started(start(&mut world, key, request), b"deliver");
        let row = live_task(&world, task);
        let expected = wall.unwrap_or_else(|| Wall::from_nanos(row.created_at.as_nanos() + RECIPE_SPAN.as_nanos()));
        assert_eq!(row.authority.budget.deadline, Some(expected));
    }
}

#[test]
fn a_milestone_refuses_a_goal_deadline_past_its_own() {
    let gather = [GATHER, b"deadline = 300\n"].concat();
    let mut world = method_world(
        unadopted_with(&bounded_defaults(ROLE_CEILING)),
        &[(WAY_FILE, b"offer = ['gather']\n"), (CHARTER, CHARTER_WORDS), (b".temper/ways/gather.toml", &gather)],
    );
    let mut milestone = call(None);
    milestone.values.deadline = Some(WorkDeadline::At(CEILING));
    let (parent, _, _) = started(start(&mut world, 151, milestone), b"gather");
    let mut child = call(None);
    child.into = Some(parent);
    world.advance_to(Time::from_nanos(EARLIER.as_nanos()));
    let before = world.root.deployment().tasks;
    let words = format!(
        "deadline: way `gather`'s `goal` asks 1970-01-01T00:05:30Z, later than 1970-01-01T00:02:00Z, when task {parent} ends; its recipe's deadline must end by then"
    );
    assert_eq!(
        start(&mut world, 152, child),
        ApplicationAnswer::Work(WorkOutcome::Refused { words: words.into_bytes().into_boxed_slice() })
    );
    assert_eq!(world.root.deployment().tasks, before, "the refused goal makes no task");
}

#[test]
fn a_milestone_goal_keeps_its_dependency_and_inherits_its_deadline() {
    let mut world = method_world(unadopted_with(&bounded_defaults(ROLE_CEILING)), METHOD);
    let live = prerequisite(&mut world, 151);
    let mut milestone = call(Some(b"gather"));
    milestone.values.budget = Some(tasks::TemplateBudget::Amount(400));
    milestone.values.deadline = Some(WorkDeadline::At(CEILING));
    let (parent, _, _) = started(start(&mut world, 152, milestone), b"gather");
    let mut child = call(None);
    child.into = Some(parent);
    child.values.deadline = Some(WorkDeadline::At(EARLIER));
    child.after = Box::new([live]);
    let (task, _, _) = started(start(&mut world, 153, child), b"gather");
    let row = live_task(&world, task);
    assert_eq!(row.dependencies.as_ref(), &[live]);
    assert_eq!(row.authority.budget.deadline, Some(CEILING), "jig inherits the parent ceiling, not the override");
}

#[test]
fn priority_is_refused_for_an_untracked_start_and_used_for_a_tracked_start() {
    const START_PRIORITY: u32 = 7;
    let task_rows =
        |world: &World| world.store.rows.keys().filter(|key| matches!(key, Key::Core(core::Key::Tasks(_)))).count();
    let assert_untracked = |mut world: World, mut request: StartWork, expected: &[u8]| {
        let before = task_rows(&world);
        request.values.priority = Some(START_PRIORITY);
        let answer = start(&mut world, 151, request);
        let ApplicationAnswer::Work(WorkOutcome::Refused { words }) = answer else { panic!("{answer:?}") };
        assert_eq!(words.as_ref(), expected);
        assert_eq!(task_rows(&world), before);
        world.close();
    };
    assert_untracked(
        method_world(unadopted(), super::temper_dir::METHOD),
        call(Some(b"pair")),
        b"--priority: `plan`, the start of way `pair`, isn't tracked; only tracked work has a priority",
    );

    let mut world = sharing_method(unadopted());
    let task = start_sharing_change(&mut world, 152, b"Use the flag", Some(START_PRIORITY));
    let row = recorded_change(&mut world, task);
    assert_eq!(row.way_policy.expect("recorded change's way").priority, Some(START_PRIORITY));
    assert_eq!(row.priority, 7);
    assert_eq!(live_task(&world, task).tracked, None);
    world.close();

    let mut tracked = self::world();
    let mut request = call(Some(b"milestone"));
    request.values.priority = Some(0);
    let (task, _, _) = started(start(&mut tracked, 153, request), b"milestone");
    assert_eq!(live_task(&tracked, task).tracked, Some(0));
    tracked.close();
}

pub(super) fn start_sharing_change(world: &mut World, key: u8, words: &[u8], priority: Option<u32>) -> u64 {
    const BUDGET: u64 = 95_000; // Funds the producer and the change's work through landing.
    let mut request = call(Some(SHARE_WAY));
    request.words = words.into();
    request.values.budget = Some(tasks::TemplateBudget::Amount(BUDGET));
    request.values.priority = priority;
    started(start(world, key, request), SHARE_WAY).0
}

fn recorded_change(world: &mut World, task: u64) -> forge_top::ChangeRow {
    for _ in 0..BOUND {
        if let Some(row) = world.store.change(task) {
            return row;
        }
        world.tick();
    }
    panic!("change {task} was not recorded")
}

const PERSON_BRANCH: &[u8] = b"docs/pushed";
const SOURCE_WORDS: &[u8] = b"Fix the example\nCorrect the command in the example.";
const SOURCE_BUDGET: u64 = 20_000;
pub(super) const SHIP: &[u8] = br"headline = 'Ship reviewed code'
start = 'publish'
takes = ['diff']
[tasks.publish]
executor = 'change'
into = 'base'
producer = 'handed'
priority = 7
gates = ['release-check']
[tasks.release-check]
executor = { agent = 'careful' }
contract = 'verdict'
lens = 'release notes'
";

pub(crate) fn handed_ways(offer: &[u8]) -> World {
    two_diff_ways(offer, SHIP)
}

fn two_diff_ways(offer: &[u8], ship: &[u8]) -> World {
    method_world(
        unadopted(),
        &[
            (WAY_FILE, offer),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/land.toml", method::STOCK_LAND.text),
            (b".temper/ways/ship.toml", ship),
            (b".temper/ways/goal.toml", GOAL),
        ],
    )
}

pub(super) const LAND_FIRST_GOAL: &[u8] = b"headline = 'Build on the change'\nstart = 'goal'\ntakes = ['diff', 'words', 'documents']\n[tasks.goal]\nexecutor = { agent = 'careful' }\ntracked = true\n";
pub(crate) const DELEGATE_DIFF_OFFER: &[u8] = b"offer = ['land', 'goal', 'milestone']\n";
const MILESTONE_DEFAULT: &[u8] = b"offer = ['land', 'goal', 'milestone']\ndefault = 'milestone'\n";

pub(crate) fn delegate_diff_ways(world: World, offer: &[u8]) -> World {
    let milestone = std::str::from_utf8(GATHER)
        .expect("the gathering fixture is UTF-8 TOML")
        .replace("[tasks.milestone]", "takes = ['diff', 'words', 'documents']\n[tasks.milestone]");
    method_world(
        world,
        &[
            (WAY_FILE, offer),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/land.toml", method::STOCK_LAND.text),
            (b".temper/ways/goal.toml", LAND_FIRST_GOAL),
            (b".temper/ways/milestone.toml", milestone.as_bytes()),
        ],
    )
}

#[test]
fn unnamed_pushed_work_skips_a_delegate_exit_that_takes_diff() {
    let mut world = method_world(
        unadopted(),
        &[
            (WAY_FILE, b"offer = ['goal', 'land']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/goal.toml", LAND_FIRST_GOAL),
            (b".temper/ways/land.toml", method::STOCK_LAND.text),
        ],
    );
    let tip = world.main_tip();
    let head = push_source(&mut world, PERSON_BRANCH, tip);
    let answer = start_source(&mut world, 151, source_request(None, PERSON_BRANCH, None));
    let (task, _, _) = started(ApplicationAnswer::Work(answer), b"land");
    let row = recorded_change(&mut world, task);
    assert_eq!(live_task(&world, task).recipe.as_deref(), Some(b"land".as_slice()));
    assert_eq!(row.opened_source.expect("a handed change takes the pushed branch").branch.as_ref(), PERSON_BRANCH);
    super::ways::until(&mut world, "pushed branch taken", |world| world.store.change(task).and_then(|row| row.pull));
    assert_eq!(world.fake.branch(b"org/repo", &row.branch), Some(head));
    world.close();
}

fn land_first_world(mut world: World, land: &[u8]) -> World {
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    method_world(
        world,
        &[
            (WAY_FILE, b"offer = ['land', 'goal']\n"),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/land.toml", land),
            (b".temper/ways/goal.toml", LAND_FIRST_GOAL),
        ],
    )
}

const GOAL_BUDGET: u64 = 700; // --budget 7, in hundredths.

fn land_first_request(branch: &[u8]) -> wire::StartWork {
    let mut request = source_request(Some(b"goal"), branch, None);
    request.budget = Some(wire::WorkBudget::Amount(wire::WorkBudgetAmount { amount: GOAL_BUDGET }));
    request
}

fn host_work(world: &mut World, channel: Token) {
    let mut bounds = jig_test_profile::fixtures::bounds();
    bounds.time = Duration::from_secs(28_800);
    let model = stock::box_model();
    bounds.endpoints = Box::new([jig_domain_link::EndpointBound {
        endpoint: model.endpoint,
        window: model.window,
        output: model.output,
    }]);
    world.send(protocol::hello_with(channel, 0, 2, bounds, Box::new([])));
}

fn land_with_budget(amount: &str) -> String {
    std::str::from_utf8(method::STOCK_LAND.text)
        .expect("stock land TOML")
        .replace("[tasks.land]\n", &format!("[tasks.land]\nbudget = {amount}\n"))
}

fn unadopted_for_small_runs() -> World {
    // The scripted worker can take a goal funded with seven dollars.
    let mut defaults = temper_engine_domain_world::starting::stock_defaults();
    let mut model = stock::box_model();
    model.input_price = 1;
    model.cached_price = 1;
    model.cache_write_price = None;
    model.output_price = 1;
    model.price_unit = 1_000_000;
    defaults.models[0].model = model.clone();
    for charter in &mut defaults.charters {
        charter.policy.model = model.clone();
    }
    defaults.rules.minimum_run_spend = 2; // The cheap model's reserve and another completion.
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    World::configured_stock_limits(&defaults, &model, &limits)
}

#[test]
fn a_pushed_diff_lands_before_the_named_goal_runs() {
    // The forge fixture has a review gate even when the way adds none.
    let mut world = land_first_world(unadopted_for_small_runs(), land_with_budget("675.60").as_bytes());
    host_work(&mut world, Token::new(7));
    let base = world.main_tip();
    let head = push_source(&mut world, PERSON_BRANCH, base);
    let request = land_first_request(PERSON_BRANCH);
    let before = world.root.deployment().tasks;
    let answer = start_source(&mut world, 151, request.clone());
    let (goal, source, ignored) = started(ApplicationAnswer::Work(answer.clone()), b"goal");
    assert!(source.starts_with(b"org/repo at ") && ignored.is_empty());
    assert_eq!(world.root.deployment().tasks, before + 2);
    let landing = goal - 1;
    let change = live_task(&world, landing);
    let work = live_task(&world, goal);
    assert!(matches!(change.requester, tasks::Party::Person(_)));
    assert_eq!(work.requester, change.requester);
    assert_eq!((change.root, work.root), (landing, goal));
    assert_eq!(
        (change.recipe.as_deref(), work.recipe.as_deref()),
        (Some(b"land".as_slice()), Some(b"goal".as_slice()))
    );
    assert_eq!((change.spec.words.as_ref(), work.spec.words.as_ref()), (SOURCE_WORDS, SOURCE_WORDS));
    assert!(change.spec.parameters.contains(&tasks::Parameter::Bytes { name: 19, value: PERSON_BRANCH.into() }));
    assert_eq!(work.dependencies.as_ref(), &[landing]);
    assert_eq!(work.waiting_on.as_ref(), &[landing]);
    assert!(world.assigned.is_empty(), "the goal has not run while the change takes the branch");

    let row = recorded_change(&mut world, landing);
    super::ways::until(&mut world, "the landing opens its pull", |world| world.store.change(landing)?.pull);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_landing::await_landed(&mut world, landing);
    temper_engine_domain_world::starting::assigned(&mut world, goal);
    let landed = world.fake.object(world.main_tip()).expect("landed commit");
    let pushed = world.fake.object(head).expect("source commit");
    assert!(landed.tree.iter().eq(pushed.tree.iter()), "the landing contains the pushed tree");
    assert_eq!(world.store.change(landing).unwrap().kept, Some(translate::commit(head)));
    assert_eq!(row.title.as_ref(), b"Fix the example");
    assert_eq!(world.fake.branch(b"org/repo", PERSON_BRANCH), Some(head));

    let allocated = world.root.deployment().tasks;
    world.work_answers = Some(Vec::new());
    assert_eq!(start_source(&mut world, 151, request), answer);
    assert_eq!(world.root.deployment().tasks, allocated, "replay made no duplicate roots");
    world.close();
}

#[test]
fn a_pushed_diff_lands_before_the_stock_goal_runs() {
    let mut world = world();
    host_work(&mut world, Token::new(7));
    let base = world.main_tip();
    let head = push_source(&mut world, PERSON_BRANCH, base);
    let before = world.root.deployment().tasks;
    let request = source_request(Some(b"goal"), PERSON_BRANCH, None);
    let answer = start_source(&mut world, 151, request);
    let (goal, source, _) = started(ApplicationAnswer::Work(answer), b"goal");
    assert!(source.starts_with(b"stock at temper-engine "));
    let landing = before + 1;
    assert_eq!(goal, landing + 1);
    assert_eq!(live_task(&world, landing).recipe.as_deref(), Some(b"land".as_slice()));
    assert_eq!(live_task(&world, goal).waiting_on.as_ref(), &[landing]);
    assert!(!world.assigned.iter().any(|run| run.task == goal));

    super::ways::until(&mut world, "stock Land opens its pull", |world| world.store.change(landing)?.pull);
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_landing::await_landed(&mut world, landing);
    let run = temper_engine_domain_world::starting::assigned(&mut world, goal);
    let branch = run.workspace.repositories[0].push.as_deref().expect("goal branch");
    let tip = world.main_tip();
    assert_eq!(world.fake.branch(b"org/repo", branch), Some(tip));
    let landed = world.fake.object(tip).expect("landed commit");
    let pushed = world.fake.object(head).expect("source commit");
    assert!(landed.tree.iter().eq(pushed.tree.iter()), "the landing contains the pushed tree");
    world.close();
}

#[test]
fn landing_and_goal_keep_their_own_budgets_and_dependencies() {
    const FIXED: u64 = 125; // land.toml's 1.25, in hundredths.
    let funded = land_with_budget("1.25");
    for (land, spend) in [(method::STOCK_LAND.text, 0), (funded.as_bytes(), FIXED)] {
        let mut world = land_first_world(unadopted(), land);
        let prior = prerequisite(&mut world, 151);
        let base = world.main_tip();
        push_source(&mut world, PERSON_BRANCH, base);
        let mut request = land_first_request(PERSON_BRANCH);
        request.after = skein_lib::List::from_boxed(Box::new([prior]));
        request.repository =
            Some(wire::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() });
        let (goal, _, _) = started(ApplicationAnswer::Work(start_source(&mut world, 152, request)), b"goal");
        let landing = goal - 1;
        let change = live_task(&world, landing);
        let work = live_task(&world, goal);
        assert_eq!(change.authority.budget.spend, spend, "the landing only takes its recipe's budget");
        assert_eq!(work.authority.budget.spend, GOAL_BUDGET);
        assert!(change.dependencies.is_empty());
        assert_eq!(work.dependencies.as_ref(), &[landing, prior]);
        world.close();
    }
}

#[test]
fn land_first_gives_the_work_room_above_the_change_cap() {
    const OFFERED_TASKS: u32 = 10;
    const CHANGE_CAP: u32 = 3;
    const GOAL_ROOM: u32 = 5; // Ten minus the two roots and the three descendants for the change.
    let mut defaults = temper_engine_domain_world::starting::stock_defaults();
    let policy = &mut defaults.policies.get_mut(&1).expect("stock policy").policy;
    for role in &mut policy.roles {
        role.authority.delegation.tasks = OFFERED_TASKS;
    }
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    limits.forge.change_policy.tasks = CHANGE_CAP;
    let world = World::configured_stock_limits(&defaults, &stock::box_model(), &limits);
    let mut world = land_first_world(world, method::STOCK_LAND.text);
    let base = world.main_tip();
    push_source(&mut world, PERSON_BRANCH, base);
    let (goal, _, _) =
        started(ApplicationAnswer::Work(start_source(&mut world, 151, land_first_request(PERSON_BRANCH))), b"goal");
    let landing = goal - 1;
    assert_eq!(live_task(&world, landing).authority.delegation.tasks, CHANGE_CAP);
    assert_eq!(live_task(&world, goal).authority.delegation.tasks, GOAL_ROOM);
    world.close();
}

#[test]
fn a_failed_pushed_diff_holds_the_goal_on_its_dependency() {
    let mut world = land_first_world(unadopted(), method::STOCK_LAND.text);
    let request = land_first_request(b"not-pushed");
    let (goal, _, _) = started(ApplicationAnswer::Work(start_source(&mut world, 151, request)), b"goal");
    let landing = goal - 1;
    let ended =
        super::ways::until(&mut world, "the landing fails", |world| goal_landing::ended(world, landing).cloned());
    assert!(matches!(ended.phase, tasks::Phase::Ended(tasks::Ending::Failed { .. })));
    super::ways::until(&mut world, "the goal is held on the failed landing", |world| {
        matches!(live_task(world, goal).phase, tasks::Phase::Held { why: tasks::Hold::Dependency(task), .. } if task == landing)
            .then_some(())
    });
    world.close();
}

#[test]
fn pushed_diff_starts_still_refuse_a_milestone() {
    let mut world = delegate_diff_ways(unadopted(), DELEGATE_DIFF_OFFER);
    let before = world.root.deployment().tasks;
    let writes = world.writes.len();
    let request = source_request(Some(b"milestone"), PERSON_BRANCH, None);
    let words = b"way `milestone` makes a milestone, which can't wait for your branch to land: offer it from a chat, or land the branch first";
    assert_eq!(start_source(&mut world, 151, request), WorkOutcome::Refused { words: words.as_slice().into() });
    assert_eq!(world.root.deployment().tasks, before);
    assert_eq!(world.writes.len(), writes);
    world.close();
}

#[test]
fn named_delegate_exits_taking_diff_start_without_code() {
    const ONLY_WORK: u64 = 1; // One root without a separate landing change.
    let mut world = delegate_diff_ways(unadopted(), DELEGATE_DIFF_OFFER);
    for (key, name) in [(151, b"goal".as_slice()), (152, b"milestone")] {
        let before = world.root.deployment().tasks;
        let (task, _, _) = started(start(&mut world, key, call(Some(name))), name);
        assert_eq!(world.root.deployment().tasks, before + ONLY_WORK);
        assert!(world.store.change(task).is_none());
    }
    world.close();
}

#[test]
fn delegate_exits_taking_diff_are_words_only_defaults() {
    for (offer, expected) in [(DELEGATE_DIFF_OFFER, b"goal".as_slice()), (MILESTONE_DEFAULT, b"milestone")] {
        let mut world = delegate_diff_ways(unadopted(), offer);
        let catalogue = ways(&mut world);
        let marked: Vec<_> = catalogue.offered.iter().filter(|way| way.default).map(|way| way.name.as_ref()).collect();
        assert_eq!(marked, [expected]);
        started(start(&mut world, 151, call(None)), expected);
        world.close();
    }
}

pub(crate) fn source_request(way: Option<&[u8]>, branch: &[u8], at: Option<Box<[u8]>>) -> wire::StartWork {
    let mut request = super::ways::start_request(SOURCE_BUDGET, SOURCE_WORDS);
    request.way = way.map(Box::from);
    request.from = Some(wire::WorkFrom { branch: branch.into(), at });
    request
}

pub(crate) fn start_source(world: &mut World, key: u8, request: wire::StartWork) -> WorkOutcome {
    world.work_answers.get_or_insert_with(Vec::new);
    super::ways::application(world, key, wire::Request::StartWork(request))
}

pub(crate) fn push_source(world: &mut World, branch: &[u8], base: u64) -> u64 {
    assert_eq!(
        world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.into(), commit: base })),
        raw::Answer::Branch(raw::Created::Created)
    );
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", branch, b"docs/example.md", b"Corrected", 2)
        .expect("person pushes the source")
}

#[test]
fn pushed_work_starts_in_stock_land_or_explicitly_in_the_second_diff_way() {
    let mut stock = unadopted();
    stock.declare_settings_kinds();
    stock.adopt_landing(b"release");
    super::ways::until(&mut stock, "stock home", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number > 0).map(|_| ())
    });
    let mut ship = handed_ways(b"offer = ['land', 'ship', 'goal']\ndefault = 'goal'\n");
    for (world, wanted, way, recipe, base, origin, review, priority) in [
        (
            &mut stock,
            None,
            b"land".as_slice(),
            b"land".as_slice(),
            b"release".as_slice(),
            b"stock at temper-engine ".as_slice(),
            false,
            0,
        ),
        (&mut ship, Some(b"ship".as_slice()), b"ship", b"publish", b"main", b"org/repo at ", true, 7),
    ] {
        let parent = world.fake.branch(b"org/repo", base).expect("landing branch");
        let head = push_source(world, PERSON_BRANCH, parent);
        world.work_answers = Some(Vec::new());
        let before = world.root.deployment().tasks;
        let answer = start_source(world, 151, source_request(wanted, PERSON_BRANCH, None));
        let WorkOutcome::Started { task, way: answered, source, ignored } = answer else { panic!("start: {answer:?}") };
        assert_eq!(answered.as_ref(), way);
        assert!(source.starts_with(origin) && ignored.is_empty());
        assert_eq!(world.root.deployment().tasks, before + 1);
        let row = recorded_change(world, task);
        let policy = row.way_policy.as_ref().expect("kept change policy");
        assert_eq!(policy.way.as_deref(), Some(way));
        assert_eq!(row.title.as_ref(), b"Fix the example");
        assert_eq!(row.base.as_ref(), base);
        assert_eq!(row.priority, priority);
        assert_eq!(row.opened_source.expect("pushed source").branch.as_ref(), PERSON_BRANCH);
        assert_eq!(row.goal, None);
        if review {
            let gate = policy.gates.iter().find(|gate| gate.name.as_ref() == b"release-check").expect("ship's gate");
            assert!(row.change.gates.iter().any(|entry| policy.gate(entry.number) == Some(gate)));
        } else {
            assert!(policy.gates.is_empty());
        }
        let member = live_task(world, task);
        assert_eq!(member.root, task);
        assert_eq!(member.recipe.as_deref(), Some(recipe));
        assert_eq!(member.spec.words.as_ref(), SOURCE_WORDS);
        assert_eq!(member.authority.budget.spend, SOURCE_BUDGET);
        assert!(member.spec.parameters.contains(&tasks::Parameter::Bytes { name: 19, value: PERSON_BRANCH.into() }));
        assert!(
            !member
                .spec
                .parameters
                .iter()
                .any(|parameter| matches!(parameter, tasks::Parameter::Number { name: 20, .. }))
        );
        let kept = test_access::core(world.root.test_engine()).work(task).expect("kept work");
        assert_eq!(kept.name.as_ref(), way);
        assert_eq!(kept.source, source);
        super::ways::until(world, "pushed branch taken", |world| world.store.change(task).and_then(|row| row.pull));
        assert_eq!(world.fake.branch(b"org/repo", &row.branch), Some(head));
        assert_eq!(world.fake.branch(b"org/repo", PERSON_BRANCH), Some(head));
        assert!(world.assigned.is_empty(), "no producing agent");
    }
    stock.close();
    ship.close();
}

#[test]
fn pushed_work_refuses_source_and_way_mismatches_before_admission() {
    let mut stock = world();
    let mut no_diff = installed();
    let mut unread = unadopted();
    unread.refuse_temper_reads(true);
    unread.adopt();
    let mut no_repository = unadopted();
    no_repository.sign_in();
    for (world, rows) in [
        (
            &mut stock,
            &[
                (Some(b"land".as_slice()), None, "way `land` lands code you hand in: give --from BRANCH"),
                (
                    Some(b"milestone".as_slice()),
                    Some(PERSON_BRANCH),
                    "way `milestone` makes a milestone, which can't wait for your branch to land: offer it from a chat, or land the branch first",
                ),
                (Some(b"change".as_slice()), Some(PERSON_BRANCH), "way `change` takes no code: leave out --from"),
            ][..],
        ),
        (&mut no_diff, &[(None, Some(PERSON_BRANCH), "project-1 offers no way that lands code you hand in")][..]),
        (
            &mut no_repository,
            &[(None, Some(PERSON_BRANCH), "project project-1 has no repository a change lands into")][..],
        ),
    ] {
        world.work_answers = Some(Vec::new());
        let before = world.root.deployment().tasks;
        let writes = world.writes.len();
        for (index, (way, branch, expected)) in rows.iter().enumerate() {
            let mut request = source_request(*way, branch.unwrap_or(PERSON_BRANCH), None);
            if branch.is_none() {
                request.from = None;
            }
            let reply = start_source(world, 151 + u8::try_from(index).expect("refusal table"), request);
            assert_eq!(reply, WorkOutcome::Refused { words: expected.as_bytes().into() });
        }
        assert_eq!(world.root.deployment().tasks, before);
        assert_eq!(world.writes.len(), writes);
    }
    unread.work_answers = Some(Vec::new());
    let before = unread.root.deployment().tasks;
    assert_eq!(ways(&mut unread).state, WorkWaysState::Unread);
    assert_eq!(start_source(&mut unread, 151, source_request(None, PERSON_BRANCH, None)), WorkOutcome::Unread);
    assert_eq!(unread.root.deployment().tasks, before);
    stock.close();
    no_diff.close();
    unread.close();
    no_repository.close();
}

#[test]
fn pushed_work_never_falls_through_to_another_way_if_resolution_refuses() {
    let ship = std::str::from_utf8(SHIP)
        .expect("ship TOML")
        .replace("priority = 7", "landing = { approvals = [{ role = 'owner', people = 16 }] }");
    let mut world = two_diff_ways(b"offer = ['ship', 'land']\n", ship.as_bytes());
    let before = world.root.deployment().tasks;
    let answer = start_source(&mut world, 151, source_request(None, PERSON_BRANCH, None));
    let WorkOutcome::Refused { words } = answer else { panic!("start: {answer:?}") };
    assert!(String::from_utf8_lossy(&words).contains("requires 16 distinct known forge people"), "{words:?}");
    assert_eq!(world.root.deployment().tasks, before);
    let answer = start_source(&mut world, 152, source_request(Some(b"land"), PERSON_BRANCH, None));
    assert!(matches!(answer, WorkOutcome::Started { way, .. } if way.as_ref() == b"land"));
    world.close();
}

#[test]
fn a_change_records_its_work_way_share_and_priority() {
    use forge_top::change_way::ChangeShare;
    let mut world = sharing_method(unadopted());
    let task = start_sharing_change(&mut world, 151, b"Keep this change's way", None);
    let row = recorded_change(&mut world, task);
    let policy = row.way_policy.expect("recorded change's way");
    let work = test_access::core(world.root.test_engine()).work(task).expect("jig's recorded work");
    assert_eq!(policy.way.as_ref(), Some(&work.name));
    assert_eq!(policy.priority, Some(SHARE_RECIPE_PRIORITY));
    assert_eq!(row.priority, 5);
    assert_eq!(
        policy.share,
        Some(ChangeShare { alone: false, with: Some(Box::new([SHARE_WAY.into()])), at_most: Some(2), combine: None })
    );
    world.close();
}

#[test]
fn stock_work_uses_stock_ways_without_changing_jig_create() {
    let mut world = adopted(unadopted().with_budgets_on());
    let available = ways(&mut world);
    assert_eq!(available.state, WorkWaysState::Stock);
    assert!(available.ignored.is_empty());
    assert!(available.offered.iter().all(|way| way.ignored.is_empty()));
    let mut default = None;
    for (index, offered) in method::stock_ways().iter().enumerate() {
        let key = 151 + u8::try_from(index).expect("stock list fits");
        let way = method::read_way(offered.name, offered.text).expect("stock way reads");
        assert_eq!(available.offered[index].name.as_ref(), offered.name);
        let request = start(&mut world, key, call(Some(offered.name)));
        if method::exit_kind(&way) == Some(method::ExitKind::Landing) {
            let row = &available.offered[index];
            assert_eq!(row.start.as_deref(), Some(b"change".as_slice()));
            assert_eq!(row.takes.as_ref(), &[forge_top::CopyExitTake::Diff]);
            assert_eq!(
                row.inputs.as_ref(),
                &[
                    Box::from(b"repository".as_slice()),
                    Box::from(b"priority".as_slice()),
                    Box::from(b"from".as_slice())
                ]
            );
            assert!(!row.default);
            let name = std::str::from_utf8(offered.name).unwrap();
            exact_refusal(request, &format!("way `{name}` lands code you hand in: give --from BRANCH"));
        } else {
            let (task, source, _) = started(request, offered.name);
            assert!(source.starts_with(b"stock at temper-engine "));
            let row = live_task(&world, task);
            assert_eq!((row.work, row.recipe.as_deref()), (task, Some(way.start.as_ref())));
            assert_eq!(test_access::core(world.root.test_engine()).work(task).unwrap().revision, 0);
            assert_eq!(available.offered[index].default, default.is_none());
            default.get_or_insert(offered.name);
            match offered.name {
                b"change" => assert_work_shown(&mut world, task, b"change", b"Change"),
                b"goal" => assert_work_shown(&mut world, task, b"goal", b"Goal"),
                _ => {}
            }
        }
    }
    started(start(&mut world, 157, call(None)), default.expect("stock default"));

    let raw_goal = goal_closes::legacy_goal_ask(&mut world, 2, b"Make a raw goal");
    let (ask, _) = crate::root_routes::open_chat::client_request_with_models(&raw_goal, Box::new([]));
    let allocated = world.root.deployment().tasks;
    let replies = world.web_replies.len();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act {
            by: jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(159)),
                sign_in: world.signed_in.expect("owner"),
                key: [159; 16],
            },
            scope: ask.scope,
            ops: ask.ops,
            compound: ask.compound,
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.until(Until::Ready);
    assert_eq!(
        &world.web_replies[replies..],
        &[people::Reply::Refused(people::Refusal::Recipe {
            words: b"task 1 would be a root of work, which starts in a way; project-1 offers change, goal, milestone"
                .as_slice()
                .into(),
        })]
    );
    assert_eq!(world.root.deployment().tasks, allocated);

    // Ask temper is still made by jig's Create, not by a way.
    let mut ask = adoption_chat(&world);
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
        ask.ops.get_mut(0)
    else {
        panic!("report batch")
    };
    batch[0].executor = people::TaskExecutor::Agent { charter: 11 };
    let people::Outcome::Created { first: plain, .. } = milestones::ask(&mut world, 158, ask) else {
        panic!("plain jig creation")
    };
    assert_eq!(test_access::core(world.root.test_engine()).work(plain), None);
    let row = live_task(&world, plain);
    let tasks::Party::Person(person) = row.requester else { panic!("plain creation by a person") };
    assert!(world.work_path(plain, person, None).is_none());
    assert_eq!(row.recipe, None);
    assert_eq!(row.llm(), None);
    world.close();
}

#[test]
fn a_projects_catalogue_decides_the_start_and_refusals() {
    const OFFER: &[u8] = b"offer = ['land', 'fix', 'build', 'plan', 'quick-chat']\n";
    let explicit = [OFFER, b"default = 'build'\n"].concat();
    let build = [GOAL, b"holds = ['branch']\n"].concat();
    let untracked = b"headline = 'Ask a reader'\nstart = 'talk'\n[tasks.talk]\nexecutor = { agent = 'careful' }\n";
    let mut world = method_world(
        unadopted().with_budgets_on(),
        &[
            (WAY_FILE, &explicit),
            (CHARTER, CHARTER_WORDS),
            (b".temper/ways/land.toml", temper_protocol_temper_dir::STOCK_LAND.text),
            (b".temper/ways/fix.toml", GIVE),
            (b".temper/ways/build.toml", &build),
            (b".temper/ways/plan.toml", GATHER),
            (b".temper/ways/quick-chat.toml", untracked),
        ],
    );
    let (build, _, _) = started(start(&mut world, 151, call(None)), b"build");
    assert!(matches!(live_task(&world, build).executor(), tasks::Executor::Agent { .. }));
    let blocked = prerequisite(&mut world, 152);
    let (fix, _, _) = started(start(&mut world, 153, call(Some(b"fix"))), b"fix");
    let not_offered = start(&mut world, 154, call(Some(b"fast")));
    refused(not_offered.clone(), "way `fast` isn't offered in ");
    refused(not_offered, "; it offers land, fix, build, plan, quick-chat");
    exact_refusal(start(&mut world, 155, call(Some(b"land"))), "way `land` lands code you hand in: give --from BRANCH");
    let mut request = call(Some(b"fix"));
    request.into = Some(fix);
    exact_refusal(
        start(&mut world, 156, request),
        &format!("--into: task {fix}'s way decides what it adds; name no way beside it"),
    );
    let mut request = call(None);
    request.into = Some(blocked);
    exact_refusal(start(&mut world, 157, request.clone()), &format!("--into: task {blocked} has no way"));
    request.into = Some(fix);
    exact_refusal(
        start(&mut world, 158, request.clone()),
        "--into: way `fix` starts with a change; --into needs a gathering",
    );
    let mut repo = call(Some(b"plan"));
    repo.repository =
        Some(forge_top::DraftRepository { owner: b"org".as_slice().into(), name: b"repo".as_slice().into() });
    exact_refusal(
        start(&mut world, 159, repo),
        "--repository: way `plan` starts with a gathering, which holds no branch and makes no change",
    );
    let mut priority = call(Some(b"quick-chat"));
    priority.values.priority = Some(7);
    exact_refusal(
        start(&mut world, 160, priority),
        "--priority: `talk`, the start of way `quick-chat`, isn't tracked; only tracked work has a priority",
    );

    let mut plan = call(Some(b"plan"));
    plan.values.budget = Some(tasks::TemplateBudget::Amount(400));
    let (plan, _, _) = started(start(&mut world, 161, plan), b"plan");
    request.into = Some(plan);
    request.words = b"Outline the repairs".as_slice().into();
    let (task, _, _) = started(start(&mut world, 162, request), b"plan");
    let row = live_task(&world, task);
    assert_eq!(
        (row.work, row.requester, row.recipe.as_deref()),
        (plan, tasks::Party::Task(plan), Some(b"goal".as_slice()))
    );
    assert_eq!(row.spec.words.as_ref(), b"Outline the repairs");

    publish(&mut world, &[(WAY_FILE, OFFER)], false);
    started(start(&mut world, 163, call(None)), b"fix");
    publish(&mut world, &[(WAY_FILE, b"offer = ['land']\n")], false);
    let missing_default = start(&mut world, 164, call(None));
    refused(missing_default.clone(), "no default way in ");
    refused(missing_default, "; it offers land");
    world.close();
}

#[test]
fn work_refusals_order_offer_resolution_signers_and_admission() {
    let mut world = method_world(unadopted().with_budgets_on(), METHOD);
    let revision = world.root.project_temper_revision(PROJECT).expect("adopted method").number;
    let mut request = call(Some(b"missing"));
    request.values.budget = Some(tasks::TemplateBudget::Amount(u64::MAX));
    request.values.approvals =
        Some(Box::new([engine::WorkApproval { role: 0, people: 0, freshness: engine::WorkFreshness::Clean }]));
    refused(start(&mut world, 151, request.clone()), "it offers talk, give, grind, deliver, gather");
    request.way = Some(b"talk".as_slice().into());
    exact_refusal(
        start(&mut world, 152, request.clone()),
        "way `talk` starts with an agent in a conversation; only a chat holds one",
    );
    request.way = Some(b"give".as_slice().into());
    refused(start(&mut world, 153, request.clone()), "does not resolve: invalid approval for role 0");
    request.values.approvals.as_mut().unwrap()[0].people = 16;
    refused(start(&mut world, 154, request.clone()), "requires 16 distinct known forge people");
    request.values.approvals = Some(Box::new([]));
    assert!(matches!(start(&mut world, 155, request), ApplicationAnswer::Adopt(ApplicationOutcome::CoreRefused(_))));

    let refused_revision = publish(&mut world, &[(WAY_FILE, b"format = 99\noffer = ['talk']\n")], true);
    assert_eq!(refused_revision.number, revision);
    let listed = ways(&mut world);
    assert!(matches!(listed.state, WorkWaysState::Own { revision: listed, .. } if listed == revision));
    assert_eq!(listed.refused, refused_revision.refused.map(|refusal| refusal.words));
    started(start(&mut world, 156, call(None)), b"deliver");
    world.oracle_settle();
    let mut world = approval_identity::approval_identity_world(world, false, true, false, true);
    let mut request = call(Some(b"give"));
    request.values.approvals =
        Some(Box::new([engine::WorkApproval { role: 0, people: 1, freshness: engine::WorkFreshness::Clean }]));
    refused(start(&mut world, 157, request), "the playground's forge has no accounts, so no one can approve there");
    world.close();
}

#[test]
fn work_with_a_home_takes_stock_after_a_judged_fault_but_not_an_old_home() {
    let mut world = unadopted();
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", WAY_FILE, b"format = 99\n", 7).unwrap();
    world.adopt();
    let invalid = (0..BOUND)
        .find_map(|_| {
            world.tick();
            world.root.project_temper_revision(PROJECT).filter(|row| row.refused.is_some()).cloned()
        })
        .expect("first method refusal");
    world.work_answers = Some(Vec::new());
    assert_eq!(invalid.number, 0);
    let call = call(Some(b"missing"));
    refused(start(&mut world, 151, call.clone()), "it offers land, change, goal, milestone");
    let read = ways(&mut world);
    assert_eq!(read.state, WorkWaysState::Stock);
    assert_eq!(read.refused, invalid.refused.as_ref().map(|refused| refused.words.clone()));

    let old_home = forge_top::DotTemperRevision {
        home: skein_forge::api::Repository { forge: invalid.home.forge, repository: invalid.home.repository + 1 },
        number: 1,
        commit: Some(translate::commit(1)),
        method: false,
        files: Box::new([]),
        ..invalid
    };
    world.store.seed(
        Box::new([Record::Forge { row: Box::new(forge_top::Stored::DotTemperRevision(old_home)) }]),
        Box::new([]),
    );
    world.refuse_temper_reads(true);
    world.crash_restart(93);
    world.sign_in();
    assert_eq!(start(&mut world, 152, call), ApplicationAnswer::Work(WorkOutcome::Unread));
    assert_eq!(ways(&mut world).state, WorkWaysState::Unread);
}

#[test]
fn moving_work_keeps_landing_overrides_and_start_and_move_replay_after_restart() {
    let mut world = installed();
    let first = world.root.project_temper_revision(PROJECT).expect("adopted method").clone();
    let mut request = call(Some(b"give"));
    request.values.ci = Some(false);
    request.values.up_to_date = Some(true);
    request.values.approvals = Some(Box::new([]));
    let original = start(&mut world, 151, request.clone());
    let (task, _, _) = started(original.clone(), b"give");
    assert_work_shown(&mut world, task, b"give", b"Give it");
    let held = test_access::core(world.root.test_engine()).work(task).unwrap().clone();
    assert_eq!(held.revision, first.number);
    let new = publish(
        &mut world,
        &[(
            b".temper/ways/give.toml",
            &GIVE
                .strip_prefix(b"headline = 'Give it'")
                .map_or_else(|| panic!("way heading"), |rest| [b"headline = 'Give it now'".as_slice(), rest].concat()),
        )],
        false,
    );
    assert_eq!(test_access::core(world.root.test_engine()).work(task), Some(&held));
    let moved = ApplicationAnswer::Work(WorkOutcome::Moved { revision: new.number });
    let move_work = Application::MoveWork { task };
    assert_eq!(application(&mut world, 152, 152, move_work.clone()), moved);
    assert_work_shown(&mut world, task, b"give", b"Give it now");
    let updated = test_access::core(world.root.test_engine()).work(task).unwrap();
    assert_eq!(updated.revision, new.number);
    assert_ne!(updated.source, held.source);
    let values = |parameters: &[tasks::Parameter]| {
        parameters
            .iter()
            .find(|value| matches!(value, tasks::Parameter::Bytes { name: WORK_LANDING, .. }))
            .unwrap()
            .clone()
    };
    assert_eq!(values(&updated.parameters), values(&held.parameters));
    assert_eq!(
        values(&held.parameters),
        tasks::Parameter::Bytes {
            name: WORK_LANDING,
            value: b"[landing]\nci = false\nup_to_date = true\napprovals = []\n".as_slice().into()
        }
    );

    world.crash_restart(91);
    world.sign_in();
    let new_start = Application::StartWork(Box::new(request));
    assert_eq!(application(&mut world, 151, 153, new_start), original);
    assert_eq!(application(&mut world, 152, 154, move_work.clone()), moved);
    let roots = world
        .store
        .rows
        .values()
        .filter(|row| matches!(row, Record::Core(core::Record::Tasks(tasks::Stored::Work(_)))))
        .count();
    assert_eq!(roots, 1, "replay must not create again");
    refused(application(&mut world, 155, 155, move_work.clone()), "already at this revision");

    publish(&mut world, &[(WAY_FILE, b"offer = ['talk']\n")], false);
    refused(application(&mut world, 156, 156, move_work.clone()), "way `give` isn't offered");
    publish(&mut world, &[(WAY_FILE, b"offer = ['give']\n"), (b".temper/ways/give.toml", TALK)], false);
    refused(application(&mut world, 157, 157, move_work.clone()), "the new way lacks the work's live recipe `change`");
    let renamed = std::str::from_utf8(GIVE)
        .unwrap()
        .replace("start = 'change'", "start = 'new-change'")
        .replace("[tasks.change]", "[tasks.new-change]");
    publish(&mut world, &[(b".temper/ways/give.toml", renamed.as_bytes())], false);
    refused(application(&mut world, 158, 158, move_work.clone()), "lacks the work's live recipe `change`");
    // A tree that fails now leaves the latest kept revision in place. Model a kept file whose
    // links a former build took but the resolver cannot bind in this build.
    let missing = std::str::from_utf8(GIVE).unwrap().replace("agent = 'careful'", "agent = 'missing'");
    let mut kept = publish(&mut world, &[(b".temper/ways/give.toml", missing.as_bytes())], true);
    kept.number += 1;
    let file = kept.files.iter_mut().find(|file| file.path.as_ref() == b".temper/ways/give.toml").unwrap();
    file.bytes = missing.into_bytes().into_boxed_slice();
    world
        .store
        .seed(Box::new([Record::Forge { row: Box::new(forge_top::Stored::DotTemperRevision(kept)) }]), Box::new([]));
    world.crash_restart(94);
    world.sign_in();
    refused(application(&mut world, 159, 159, move_work), "way `give` isn't offered");
    assert_eq!(test_access::core(world.root.test_engine()).work(task).unwrap().revision, new.number);
    world.close();
}

#[path = "work/use_tools.rs"]
pub(crate) mod use_tools;
pub(super) use use_tools::milestone_goal_with_relay;

#[path = "work/copies.rs"]
pub(crate) mod copies;
pub(super) use copies::accepted_goal;
pub(super) use copies::offer_for_test;
pub(crate) use copies::{seeded_copy_accepts, seeded_multiple_exits};
