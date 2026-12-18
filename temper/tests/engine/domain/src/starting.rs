//! Shared forge-world starts in a way (temper/docs/design/domain/ways/roots.md, 1).
use crate::forge_routes::{World, box_limits};
use crate::stock;
use jig_domain_core as core;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain as fake;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain::ways::WorkValues;
use temper_engine_domain::{Application, ApplicationAnswer, StartChat, StartWork};
use temper_engine_domain_forge::{self as forge_top, WorkOutcome};
use temper_engine_forge_world::translate;

const PROJECT: u32 = 1;
const BOUND: u64 = 256;

/// Stock settings with the scripted worker's model as the only catalogue entry.
pub fn stock_defaults() -> jig_domain_core::settings::Defaults {
    static DEFAULTS: std::sync::OnceLock<jig_domain_core::settings::Defaults> = std::sync::OnceLock::new();
    crate::oracle::config::copy_defaults(DEFAULTS.get_or_init(build_stock_defaults))
}

fn build_stock_defaults() -> jig_domain_core::settings::Defaults {
    let catalogue = jig_domain_core::settings::CatalogueModel {
        first_read: None,
        number: 1,
        model: stock::box_model(),
        shown: None,
        description: None,
        picker: true,
        withdrawn: false,
        source: jig_domain_core::settings::ModelSource::Stock,
        estimated: false,
    };
    temper_engine_service_stock::stock::with_models(Box::new([catalogue]), box_limits().tasks.result_bytes)
}

#[must_use]
pub fn unadopted() -> World {
    unadopted_with(&stock_defaults())
}

#[must_use]
pub fn unadopted_with(defaults: &core::settings::Defaults) -> World {
    let limits = box_limits();
    let mut world = World::configured_stock_limits(defaults, &stock::box_model(), &limits);
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    world
}

#[must_use]
pub fn world() -> World {
    adopted(unadopted())
}

pub fn adopted(mut world: World) -> World {
    world.declare_settings_kinds();
    adopted_with_kinds(world)
}

pub(crate) fn adopted_with_kinds(mut world: World) -> World {
    world.adopt();
    wait_home(&mut world);
    world.work_answers = Some(Vec::new());
    world
}

fn wait_home(world: &mut World) {
    for _ in 0..BOUND {
        if world.root.project_temper_revision(PROJECT).is_some_and(|row| row.number > 0) {
            return;
        }
        world.tick();
    }
    panic!("home wasn't read: {:?}", world.root.project_temper_revision(PROJECT));
}

/// A project delegate way with the stock recipes that accepts only words and documents.
#[must_use]
pub fn words_documents_way(name: &[u8]) -> String {
    let way = temper_protocol_ways::stock_ways().iter().find(|way| way.name == name).expect("stock way");
    let text = std::str::from_utf8(way.text).expect("stock way is UTF-8");
    let (header, takes) = text.split_once("\ntakes = ").expect("stock way declares takes");
    let (_, recipes) = takes.split_once('\n').expect("takes precedes the recipes");
    format!("{header}\ntakes = [\"words\", \"documents\"]\n{recipes}")
}

pub fn put_files(world: &mut World, files: &[(&[u8], &[u8])]) -> u64 {
    let mut tip = world.fake.branch(b"org/repo", b"main").expect("home main");
    for (path, bytes) in files {
        tip = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", path, bytes, 7)
            .expect("publish a method file");
    }
    tip
}

pub fn method_world(mut world: World, files: &[(&[u8], &[u8])]) -> World {
    // These stories start with an existing method. Read it through real
    // adoption, without booting once against an empty home just for setup.
    let tip = put_files(&mut world, files);
    let world = adopted(world);
    let revision = world.root.project_temper_revision(PROJECT).expect("adopted method");
    assert_eq!(revision.commit, Some(translate::commit(tip)));
    world
}

/// Install the method before adopting a repository whose checks are not a CI gate.
pub fn method_world_without_ci(mut world: World, files: &[(&[u8], &[u8])]) -> World {
    let tip = put_files(&mut world, files);
    world.declare_settings_kinds();
    world.adopt_with_checks(false, Box::new([1]));
    wait_home(&mut world);
    let revision = world.root.project_temper_revision(PROJECT).expect("adopted method");
    assert_eq!(revision.commit, Some(translate::commit(tip)));
    world.work_answers = Some(Vec::new());
    world
}

pub fn publish(world: &mut World, files: &[(&[u8], &[u8])], refused: bool) -> forge_top::DotTemperRevision {
    let tip = put_files(world, files);
    let commit = translate::commit(tip);
    // A restart reads the home even when no branch watch has seen its previous tip.
    world.crash_restart(tip);
    world.sign_in();
    for _ in 0..BOUND {
        if let Some(row) = world.root.project_temper_revision(PROJECT) {
            let observed = if refused { row.refused.as_ref().and_then(|last| last.commit) } else { row.commit };
            if observed == Some(commit) {
                return row.clone();
            }
        }
        world.tick();
    }
    panic!("revision wasn't read at {tip}: {:?}", world.root.project_temper_revision(PROJECT));
}

/// Start work on an already adopted project, waiting only for its initial home read.
#[must_use]
pub fn task(world: &mut World, key: u8, call: StartWork, way: &[u8]) -> u64 {
    wait_home(world);
    world.work_answers.get_or_insert_with(Vec::new);
    started(start(world, key, call), way).0
}

pub fn call(way: Option<&[u8]>) -> StartWork {
    StartWork {
        project: PROJECT,
        way: way.map(Box::from),
        words: b"Fix a typo in the docs".as_slice().into(),
        repository: None,
        into: None,
        from: None,
        after: Box::new([]),
        llm: None,
        values: WorkValues { budget: Some(tasks::TemplateBudget::Amount(100)), ..WorkValues::EMPTY },
    }
}

pub fn send_application(world: &mut World, key: u8, reply: u64, request: Application) {
    let digest = if let Application::AcceptOffer(call) = &request {
        use temper_client_protocol_wire::{requesting, v1 as w};
        let budget = match call.budget {
            forge_top::OpenBudget::Amount(amount) => w::OpenBudget::Amount(w::OpenAmount { amount }),
            forge_top::OpenBudget::AsAllowed => w::OpenBudget::AsAllowed,
        };
        let offer = w::AcceptOffer { project: call.project, task: call.task, offer: call.offer, budget };
        skein_lib::sha256::digest(&requesting(&w::Requesting { request: w::Request::AcceptOffer(offer) }))
    } else {
        [key; 32]
    };
    // Work starts in the project it names; any other request goes to the seed project.
    let project = match &request {
        Application::StartWork(call) => call.project,
        Application::StartChat(call) => call.project,
        _ => PROJECT,
    };
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(project),
        reply_to: ReplyTo::new(Token::new(reply)),
        sign_in: world.signed_in.expect("signed-in owner"),
        key: [key; 16],
        digest,
        carried: None,
        request,
    }));
}

pub fn application(world: &mut World, key: u8, reply: u64, request: Application) -> ApplicationAnswer {
    send_application(world, key, reply, request);
    for _ in 0..BOUND {
        if let Some((_, answer)) =
            world.work_answers.as_ref().expect("recording work answers").iter().rev().find(|(to, _)| to.raw() == reply)
        {
            return answer.clone();
        }
        world.tick();
    }
    panic!("work application {key} didn't answer: {:?}", world.web_replies);
}

pub fn start(world: &mut World, key: u8, call: StartWork) -> ApplicationAnswer {
    application(world, key, u64::from(key), Application::StartWork(Box::new(call)))
}

/// The started task, the source of its way, and any ignored settings.
pub type Started = (u64, Box<[u8]>, Box<[Box<[u8]>]>);

pub fn begin_chat(world: &mut World, key: u8, call: StartChat) -> ApplicationAnswer {
    application(world, key, u64::from(key), Application::StartChat(Box::new(call)))
}

#[expect(clippy::must_use_candidate, reason = "Callers may only need the assertion that work started in this way.")]
pub fn started(answer: ApplicationAnswer, expected_way: &[u8]) -> Started {
    let ApplicationAnswer::Work(WorkOutcome::Started { task, way, source, ignored }) = answer else {
        panic!("start refused: {answer:?}");
    };
    assert_eq!(way.as_ref(), expected_way);
    (task, source, ignored)
}

pub fn refused(answer: ApplicationAnswer, text: &str) {
    let ApplicationAnswer::Work(WorkOutcome::Refused { words }) = answer else { panic!("expected {text}: {answer:?}") };
    let words = std::str::from_utf8(&words).expect("refusal is text");
    assert!(words.contains(text), "{words:?} should name {text:?}");
}

/// A small project's tracked report, without a branch to hold or changes to make.
pub const REPORT_GOAL: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['goal']\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nComplete the task within its authority.\n"),
    (
        b".temper/ways/goal.toml",
        br"headline = 'Goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
",
    ),
];

/// The same tracked report, delegating changes directly into the repository's base.
pub const MAIN_GOAL: &[(&[u8], &[u8])] = &[
    REPORT_GOAL[0],
    REPORT_GOAL[1],
    (b".temper/charters/build.md", b"+++\nsettings = 'implementer'\n+++\nComplete the task within its authority.\n"),
    (
        b".temper/ways/goal.toml",
        br"headline = 'Goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
];

/// Keep the scripted charter policies and provide the deployment names and shapes a start resolves.
pub fn scripted_goal_settings(config: &mut engine::Config, report_words: u32) {
    for charter in &mut config.core.defaults.charters {
        let name: &[u8] = match charter.number {
            1 => b"goal",
            2 => b"implementer",
            4 => b"reviewer",
            _ => continue,
        };
        charter.name = Some(name.into());
    }
    let mut shapes = config.core.defaults.templates.clone().into_vec();
    let goal = shapes.iter_mut().find(|row| row.number == 2).expect("goal shape");
    goal.contract = tasks::Contract::Report { words: report_words };
    if shapes.iter().all(|row| row.number != 8) {
        let mut gathering = shapes.iter().find(|row| row.number == 2).expect("goal shape").clone();
        gathering.number = 8;
        gathering.shown = b"milestone".as_slice().into();
        shapes.push(gathering);
    }
    config.core.defaults.templates = shapes.into_boxed_slice();
}

/// The goal itself holds a branch, but its delegated changes still land into main.
pub const HELD_MAIN_GOAL: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['change', 'goal']\n"),
    MAIN_GOAL[1],
    MAIN_GOAL[2],
    (
        b".temper/ways/goal.toml",
        br"headline = 'Goal'
start = 'goal'
[tasks.goal]
executor = { agent = 'goal' }
holds = ['branch']
lands = 'whole'
into = 'base'
gates = []
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
    (
        b".temper/ways/change.toml",
        br"headline = 'Change'
start = 'change'
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
gates = []
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
];

/// A tracked report, with its authority set at the start rather than on a Create batch.
#[must_use]
pub fn goal_call(way: &[u8], project: u32, words: &[u8], terms: jig_test_profile::fixtures::Goal) -> StartWork {
    StartWork {
        project,
        words: words.into(),
        values: WorkValues {
            budget: Some(tasks::TemplateBudget::Amount(terms.budget)),
            deadline: Some(terms.deadline.map_or(engine::ways::WorkDeadline::None, engine::ways::WorkDeadline::At)),
            priority: Some(terms.priority),
            ..WorkValues::EMPTY
        },
        ..call(Some(way))
    }
}

/// Start a goal and return the task named in the keyed application reply.
pub fn start_goal(world: &mut World, key: u8, call: StartWork) -> u64 {
    let way = call.way.clone().expect("named goal way");
    let project = call.project;
    world.work_answers.get_or_insert_with(Vec::new);
    if project == PROJECT {
        return task(world, key, call, &way);
    }
    let reply = u64::from(key);
    for _ in 0..BOUND {
        if world.root.project_temper_revision(project).is_some_and(|row| row.number > 0) {
            break;
        }
        world.tick();
    }
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(project),
        reply_to: ReplyTo::new(Token::new(reply)),
        sign_in: world.signed_in.expect("signed-in owner"),
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: Application::StartWork(Box::new(call)),
    }));
    for _ in 0..BOUND {
        if let Some((_, answer)) =
            world.work_answers.as_ref().and_then(|answers| answers.iter().rev().find(|(to, _)| to.raw() == reply))
        {
            return started(answer.clone(), &way).0;
        }
        world.tick();
    }
    panic!("project {project} goal didn't answer")
}

/// Wait for the worker assignment of this task, not the next unrelated assignment.
pub fn assigned(world: &mut World, task: u64) -> engine::Assignment {
    for _ in 0..BOUND {
        if let Some(run) = world.assigned.iter().rev().find(|run| run.task == task) {
            return run.clone();
        }
        world.tick();
    }
    panic!("started task {task} wasn't assigned: {:?}", world.assigned);
}

/// Give a direct world the settings and shapes used by its adopted report way.
pub fn configure_direct_goal(config: &mut engine::Config, limits: &engine::Limits, words: u32) {
    scripted_goal_settings(config, words);
    if config.core.kinds.is_empty() {
        config.core.kinds = temper_engine_service_stock::stock::kinds(limits, config.core.connectors[0]);
        config.kinds_stock = engine::landing_stock(&[], &skein_lib::Map::with_capacity(0), 1, 1);
    }
}

/// Start work on the direct driver, keeping the caller's session and reply number.
pub fn direct_goal(driver: &mut crate::direct::Driver, session: u64, reply: u64, key: u8, call: StartWork) -> u64 {
    let way = call.way.clone().expect("named goal way");
    let before = driver.delivered.len();
    let to = ReplyTo::new(Token::new(reply));
    driver.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(call.project),
        reply_to: ReplyTo::new(Token::new(reply)),
        sign_in: session,
        key: [key; 16],
        digest: [key; 32],
        carried: None,
        request: Application::StartWork(Box::new(call)),
    }));
    driver.settle();
    let answer = driver.delivered[before..].iter().find_map(|delivery| match delivery {
        engine::Delivery::Application { to: found, outcome: Some(answer), .. } if *found == to => Some(answer),
        _ => None,
    });
    started(answer.expect("start work reply").clone(), &way).0
}

pub fn exact_refusal(answer: ApplicationAnswer, text: &str) {
    let ApplicationAnswer::Work(WorkOutcome::Refused { words }) = answer else { panic!("{answer:?}") };
    assert_eq!(words.as_ref(), text.as_bytes());
}

pub fn ways(world: &mut World) -> engine::WorkWays {
    let before = world.ways_reads.len();
    world.send(engine::Event::Party(engine::PartyInput::ForgeRead {
        reply: ReplyTo::new(Token::new(249)),
        sign_in: world.signed_in.expect("owner signed in"),
        scope: people::ApplicationScope::Project(PROJECT),
        query: engine::ForgeRead::Ways { project: PROJECT },
    }));
    for _ in 0..BOUND {
        if let Some(ways) = world.ways_reads.get(before) {
            return ways.clone();
        }
        world.tick();
    }
    panic!("ways didn't answer: {:?}", world.reads);
}
