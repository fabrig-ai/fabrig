//! The same home before and after it lands its ways (temper/docs/design/domain/ways/README.md, 12).
mod areas;
#[path = "ways/triager.rs"]
mod triager;

use super::approval_identity::{post_approval_read, settle};
use super::goal_closer::{wait_ended, wait_landing};
use super::goal_closes::{hello_goal_worker, stock_goal_ask};
use super::goal_landing::{finish_run, status};
use super::light_rules::change_row;
use super::reviews::{next_assignment, producer_for};
use super::*;
use engine::Tool;
use jig_domain_core::{
    documents::{Watched, Window},
    test_access,
};
use skein_forge::api::{Read, Write as ForgeWrite};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_service_vocabulary::{family, forges::Forges};
use temper_protocol_reaches::{Class, Classes, Item, Kind, Subject};
use temper_protocol_temper_dir::{read_change, stock_ways};

const PROJECT: u32 = 1;
const OWNER: u64 = 7;
const WRITER: u64 = 2;
const STEPS: u32 = 1000;
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const HAND: &[u8] = b"hand-it-over";
const MILESTONE: &[u8] = b"milestone";
const WAYS_PATH: &[u8] = b".temper/ways.toml";
const WATCH: Token = Token::new(900);
const HAND_PATH: &[u8] = b".temper/ways/hand-it-over.toml";
const SECOND_OPINION_PATH: &[u8] = b".temper/ways/second-opinion.toml";
const SECOND_OPINION_DEFAULTS: &[u8] = br#"offer = ["second-opinion"]
[default]
change = "second-opinion"
[[defaults.sets]]
name = "docs"
patterns = ["docs/**"]
[[defaults.rules]]
sets = ["docs"]
unless_only = true
gates = ["safety"]
[tasks.safety]
executor = { agent = "safety" }
contract = "verdict"
lens = "data safety"
advisory = true
"#;
// With no gate list, the change inherits the stock deployment review.
const SECOND_OPINION: &[u8] = br#"headline = "Second opinion"
start = "change"
[tasks.change]
executor = "change"
producer = "build"
[tasks.build]
executor = { agent = "implementer" }
contract = "change"
"#;
const OFFER: &[u8] =
    b"offer = ['hand-it-over', 'milestone']\n[default]\nchange = 'hand-it-over'\nmilestone = 'milestone'\n";
const BUILD_WORDS: &[u8] = b"Build the examples as described in this project.";
const REVIEW_WORDS: &[u8] = b"Review the examples against this project's requirements.";
const SAFETY_WORDS: &[u8] = b"Review changes to how this project handles data.";
const GOAL_WORDS: &[u8] = b"Plan the examples and delegate the updates.";

#[test]
fn a_home_lands_its_ways_and_runs_work_by_them() {
    let mut world = world();
    let before = revision(&world);
    assert!(!before.method);
    let legacy = legacy_goal(&mut world);

    let hand = stock_way(HAND);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let goal = charter(b"goal", GOAL_WORDS);
    let sharing_milestone = std::str::from_utf8(stock_way(MILESTONE))
        .expect("stock milestone is TOML")
        .replace("[tasks.goal]", "[tasks.goal]\npriority = 6\nshare = { alone = true, combine = 'squash' }");
    let installed = land_method(
        &mut world,
        &legacy,
        101,
        HAND_PATH,
        &[
            (b".temper/ways.toml", OFFER),
            (HAND_PATH, hand),
            (b".temper/ways/milestone.toml", sharing_milestone.as_bytes()),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/reviewer.md", &review),
            (b".temper/charters/goal.md", &goal),
        ],
    );
    assert!(installed.method && installed.number > before.number);
    assert!(
        test_access::core(world.root.test_engine()).work(legacy.task).is_none(),
        "the legacy goal still has no way"
    );

    hand_it_over(&mut world, &legacy, hand, installed.number);
    goal_landing::finish_goal(&mut world, &legacy);
    milestone(&mut world);
    world.close();
}

#[test]
fn a_home_landing_redraws_the_watched_offer_in_order() {
    const CHAT: &[u8] =
        b"[chat]\nexecutor = { agent = 'goal' }\ncontract = 'report'\nholds = ['copy']\nconversation = true\n";
    let mut world = world();
    let goal = legacy_goal(&mut world);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let plan = charter(b"goal", GOAL_WORDS);
    let first = land_method(
        &mut world,
        &goal,
        101,
        WAYS_PATH,
        &[
            (WAYS_PATH, &[b"offer = ['milestone', 'hand-it-over']\n".as_slice(), CHAT].concat()),
            (HAND_PATH, stock_way(HAND)),
            (b".temper/ways/milestone.toml", stock_way(MILESTONE)),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/reviewer.md", &review),
            (b".temper/charters/goal.md", &plan),
        ],
    );
    goal_landing::finish_goal(&mut world, &goal);
    world.oracle_settle();
    let initial = watch_ways(&mut world);
    let [milestone, hand] = initial.offered.as_ref() else { panic!("two ways, not a row for chat") };
    assert_eq!((milestone.name.as_ref(), hand.name.as_ref()), (MILESTONE, HAND));
    let path = milestone.path.as_ref().expect("milestone has a path");
    let end = path
        .stops
        .iter()
        .position(|stop| stop.actor == engine::ways::Actor::Bar && stop.words.as_ref() == MAIN)
        .expect("the final bar in the goal's path");
    assert!(
        path.stops[..end]
            .iter()
            .any(|stop| stop.step == engine::ways::Step::Branch && stop.words.as_ref() == b"goal branch")
    );
    let gathered = path.gathered.as_ref().expect("milestone repeats its goal's path");
    assert_eq!(
        (gathered.first, gathered.end, gathered.recipe.as_ref()),
        (1, u32::try_from(end).unwrap(), b"goal".as_slice())
    );
    assert_eq!(path.stops[1].step, engine::ways::Step::Plan);
    assert!(hand.path.is_some());

    // A landing made directly on the forge is seen by the home's method poll.
    // There is no CI file and thus no repository-file poll to mark this watch.
    let tip = fake::advance(
        &mut world.fake,
        &world.fake_env,
        REPO,
        MAIN,
        WAYS_PATH,
        &[b"offer = ['hand-it-over']\n".as_slice(), CHAT].concat(),
        OWNER,
    )
    .expect("land a change to the offer");
    let tip = translate::commit(tip);
    world.send(engine::Event::Forge(Box::new(forge_top::Event::Hint {
        hint: skein_forge::api::Hint {
            repository: forge_world::REPO,
            change: skein_forge::api::Change::Branch(MAIN.into()),
            key: None,
        },
    })));
    world.tick();
    world.jump(world.env.limits.forge.client.hinted);
    until(&mut world, "the next home revision saved", |world| {
        world
            .root
            .project_temper_revision(PROJECT)
            .filter(|row| row.number > first.number && row.commit == Some(tip))
            .map(|_| ())
    });
    let updated = until(&mut world, "the ways watch redrawn after the home save", |world| {
        assert_eq!(world.watch_ends.as_deref(), Some([].as_slice()), "watch ended");
        let (watcher, document) = world.ways_documents.last()?;
        assert_eq!(*watcher, WATCH);
        (document.offered.len() == 1).then(|| document.clone())
    });
    let [row] = updated.offered.as_ref() else { panic!("only Hand it over remains") };
    assert_eq!(row.name.as_ref(), HAND);
    assert!(row.path.is_some());
    world.close();
}

#[test]
fn an_unread_home_has_no_offered_ways() {
    let mut world = configured_world();
    let max_bytes = temper_protocol_ways::judgement::FILE_BYTES.min(world.env.limits.forge.client.answer_bytes);
    world.scripted_forge_reads.push((
        Read::File { head: translate::commit(1), path: b".temper".as_slice().into(), max_bytes },
        Err(skein_forge::api::Error::Forbidden),
    ));
    world.adopt();
    until(&mut world, "an unread home", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number == 0 && row.refused.is_some()).map(|_| ())
    });
    let document = watch_ways(&mut world);
    assert!(document.offered.is_empty());
    assert_eq!(document.ways.len(), 3);
    assert_eq!(document.own.repository.as_deref(), Some(REPO));
    assert!(document.may_change);
    world.close();
}

fn watch_ways(world: &mut World) -> engine::ways::WaysDocument {
    super::tiers::sign_in(world);
    world.watch_ends = Some(Vec::new());
    world.send(engine::Event::Party(engine::PartyInput::Watch {
        watcher: WATCH,
        sign_in: world.signed_in.expect("owner signed in"),
        subject: Watched::Application {
            scope: people::ApplicationScope::Project(PROJECT),
            connector: 1,
            subject: Token::new(engine::ways::subject(PROJECT)),
        },
        window: Window { rows: 1, after: None },
    }));
    until(world, "the ways watch", |world| {
        assert_eq!(world.watch_ends.as_deref(), Some([].as_slice()), "watch ended");
        let (watcher, document) = world.ways_documents.first()?;
        assert_eq!(*watcher, WATCH);
        Some(document.clone())
    })
}

#[test]
fn a_way_adds_an_advisory_second_opinion_unless_only_docs_change() {
    let mut world = world();
    let legacy = legacy_goal(&mut world);
    let build = charter(b"implementer", BUILD_WORDS);
    let safety = charter(b"reviewer", SAFETY_WORDS);
    land_method(
        &mut world,
        &legacy,
        101,
        SECOND_OPINION_PATH,
        &[
            (b".temper/ways.toml", SECOND_OPINION_DEFAULTS),
            (SECOND_OPINION_PATH, SECOND_OPINION),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/safety.md", &safety),
        ],
    );
    goal_landing::finish_goal(&mut world, &legacy);

    let floor = floor_words(&world);
    for (key, path, needs_safety) in [(102, b"src/example.rs".as_slice(), true), (103, b"docs/example.md", false)] {
        let request = start_request(w::Command::Change, 95_000, b"Improve the example");
        let task = start(&mut world, key, request, b"second-opinion");
        let producer = producer_for(&mut world, task);
        let at = world.assigned.len();
        let merges = world.merges;
        produce(&mut world, task, &producer, &[(path, b"An improved example.\n")], raw::Check::Passed);

        let review = reviewer(&mut world, task, at, &floor);
        let row = change_row(&world, task);
        let way = row.way_policy.as_ref().expect("recorded way policy");
        let [stock, safety] = way.gates.as_ref() else { panic!("stock review and path-only safety") };
        assert_eq!(stock.name.as_ref(), b"review");
        assert_eq!(safety.name.as_ref(), b"safety");
        assert_eq!(row.change.gates.len(), if needs_safety { 2 } else { 1 });
        assert_eq!(row.change.gates[0].number, 1, "the stock review shares the floor gate");
        assert_eq!(world.merges, merges, "the floor's approval is still required");
        approve(&mut world, &review);

        if needs_safety {
            let gate = row.change.gates[1];
            assert_eq!(way.gate(gate.number), Some(safety));
            let run = reviewer(&mut world, task, at + 1, SAFETY_WORDS);
            let words = &live_task(&world, run.task).spec.words;
            assert!(words.split(|byte| *byte == b'\n').any(|line| line == b"Judge it by this lens: data safety"));
            finish_run(
                &mut world,
                &run,
                tasks::TaskResult::Verdict {
                    code: 2,
                    fields: Box::new([]),
                    words: b"Please add a data retention check.".as_slice().into(),
                },
            );
            until(&mut world, "the safety verdict recorded", |world| {
                change_row(world, task)
                    .verdicts
                    .iter()
                    .any(|report| report.number == gate.number && report.status == Status::Failed)
                    .then_some(())
            });
        }
        landed(&mut world, task);
        assert_eq!(world.merges, merges + 1);
        assert_eq!(change_row(&world, task).change.repairs, 0);
        assert_eq!(world.assigned.len() - at, 1 + usize::from(needs_safety), "one floor review and no repairs");
    }
    world.close();
}

#[test]
fn a_copied_reviewer_draws_only_the_floor_until_one_byte_changes() {
    use engine::ways::{Opens, Step};

    let defaults = goal_branch::stock_defaults();
    let reviewer = defaults.charters.iter().find(|charter| charter.name.as_deref() == Some(b"reviewer")).unwrap();
    let words = &reviewer.policy.instructions;
    let mut edited_words = words.to_vec();
    edited_words[0].make_ascii_lowercase();
    assert_ne!(edited_words.as_slice(), words.as_ref());
    let copy = charter(b"reviewer", words);
    let edited = charter(b"reviewer", &edited_words);
    let hand = stock_way(HAND);
    let edited_way = std::str::from_utf8(hand).unwrap().replace("agent = \"reviewer\"", "agent = \"edited-reviewer\"");
    let build = charter(b"implementer", BUILD_WORDS);
    let mut world = World::configured_stock_limits(
        &defaults,
        &stock::box_model(),
        &temper_engine_domain_world::forge_routes::box_limits(),
    );
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    world = work::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['hand-it-over', 'edited-review']\n"),
            (HAND_PATH, hand),
            (b".temper/ways/edited-review.toml", edited_way.as_bytes()),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/reviewer.md", &copy),
            (b".temper/charters/edited-reviewer.md", &edited),
        ],
    );
    let party = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner session"))
        .expect("owner");
    let floor = Opens::Gate { number: 1, charter: reviewer.number };
    for (key, way, expected) in [
        (101, HAND, vec![floor.clone()]),
        (102, b"edited-review".as_slice(), vec![floor, Opens::Recipe(b"review".as_slice().into())]),
    ] {
        let mut request = start_request(w::Command::Change, 95_000, b"Improve the example");
        request.way = Some(way.into());
        let task = start(&mut world, key, request, way);
        let path = world.work_path(task, party, None).expect("work path");
        let reviews: Vec<_> =
            path.stops.into_vec().into_iter().filter(|stop| stop.step == Step::Review).map(|stop| stop.opens).collect();
        assert_eq!(reviews, expected);
    }
    world.close();
}

fn configured_world() -> World {
    let mut world = World::configured_stock_limits_with(
        &goal_branch::stock_defaults(),
        &stock::box_model(),
        &temper_engine_domain_world::forge_routes::box_limits(),
        StoryLimits {
            settings_owner: Some(forge_top::user_key(1, OWNER)),
            goal_closer: true,
            landing_deployment: Some(Box::new([engine::LandingRule {
                sets: Box::new([]),
                connector: 1,
                kind: 4,
                enforce: true,
                pattern: authority::Pattern {
                    segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
                    last: authority::Last::Exact(MAIN.into()),
                },
                ci: false,
                up_to_date: false,
                gates: Box::new([engine::Gate { number: 1, blocking: true, freshness: engine::Freshness::Exact }]),
                approvals: Box::new([]),
            }])),
            ..StoryLimits::default()
        },
    );
    world.fake_env.limits.limits.files = 16;
    world.fake_env.limits.limits.content_bytes = 2048;
    fake::grant(&mut world.fake, REPO, OWNER, raw::Permission::Write);
    world
}

fn world() -> World {
    let mut world = configured_world();
    world.adopt();
    world.forge_reads = Some(Vec::new());
    world.work_answers = Some(Vec::new());
    let run_spend = test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    hello_goal_worker(&mut world, Token::new(7), 0, run_spend, Box::new([]));
    until(&mut world, "the initial home read", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number > 0).map(|_| ())
    });
    world
}

fn legacy_goal(world: &mut World) -> engine::Assignment {
    let ask = stock_goal_ask(world, 2, b"Adopt the repository's ways");
    let (ask, _) = crate::root_routes::open_chat::client_request_with_models(&ask, Box::new([]));
    let goal = assigned_chat(world, 100, ask);
    let row = live_task(world, goal.task);
    assert_eq!((row.work, &row.recipe), (0, &None));
    assert!(test_access::core(world.root.test_engine()).work(goal.task).is_none());
    goal
}

fn stock_way(name: &[u8]) -> &'static [u8] {
    stock_ways().iter().find(|way| way.name == name).expect("stock way").text
}

pub(super) fn charter(settings: &[u8], words: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"+++\nsettings = '", settings, b"'\n+++\n", words, b"\n"])
}

fn revision(world: &World) -> forge_top::DotTemperRevision {
    world.root.project_temper_revision(PROJECT).expect("home revision").clone()
}

fn until<T>(world: &mut World, what: &str, observed: impl Fn(&World) -> Option<T>) -> T {
    for _ in 0..STEPS {
        if let Some(value) = observed(world) {
            return value;
        }
        world.tick();
    }
    panic!("did not observe {what}; call errors: {:?}", world.call_errors);
}

pub(super) fn application(world: &mut World, key: u8, request: w::Request) -> forge_top::WorkOutcome {
    let tag = Token::new(u64::from(key));
    let scope = if matches!(request, w::Request::MoveWork(_)) {
        people::ApplicationScope::Deployment
    } else {
        people::ApplicationScope::Project(PROJECT)
    };
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        jig_protocol_engine_clients::ToApplication::Request {
            reply_to: ReplyTo::new(tag),
            sign_in: world.signed_in.expect("owner signed in"),
            key: [key; 16],
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            scope,
            record: wire::requesting(&w::Requesting { request }),
            digest: [key; 32],
            carried: None,
        },
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .expect("client wire request");
    world.send(event);
    let answer = until(world, "a work answer", |world| {
        world.work_answers.as_ref()?.iter().find_map(|(token, answer)| (*token == tag).then(|| answer.clone()))
    });
    let engine::ApplicationAnswer::Work(outcome) = answer else { panic!("work answer: {answer:?}") };
    outcome
}

pub(super) fn start_request(command: w::Command, budget: u64, words: &[u8]) -> w::StartWork {
    w::StartWork {
        project: PROJECT,
        command,
        way: None,
        words: words.into(),
        repository: None,
        milestone: None,
        budget: Some(w::WorkBudget::Amount(w::WorkBudgetAmount { amount: budget })),
        deadline: None,
        priority: None,
        llm: None,
        ci: None,
        up_to_date: None,
        approvals: None,
        after: List::from_boxed(Box::new([])),
    }
}

fn start(world: &mut World, key: u8, request: w::StartWork, expected: &[u8]) -> u64 {
    let outcome = application(world, key, w::Request::StartWork(request));
    let forge_top::WorkOutcome::Started { task, way, source, ignored } = outcome else { panic!("start: {outcome:?}") };
    assert_eq!(way.as_ref(), expected);
    assert!(source.starts_with(b"org/repo at ") && ignored.is_empty(), "{source:?}, {ignored:?}");
    task
}

fn delegate_change(world: &mut World, goal: &engine::Assignment, call: u64, words: &[u8]) -> u64 {
    let answer = world.scripted_call(
        goal,
        call,
        Tool::Change { changes: Box::new([engine::ChangeCall::words(words.into(), Some(REPO.into()))]) },
    );
    let engine::CallAnswer::Delegated(made) = answer else { panic!("delegate change: {answer:?}") };
    assert_eq!(made.len(), 1);
    made[0].task
}

pub(super) fn produce(
    world: &mut World,
    task: u64,
    producer: &engine::Assignment,
    files: &[(&[u8], &[u8])],
    ci: impl Into<Option<raw::Check>>,
) -> u64 {
    let row = change_row(world, task);
    let mut head = world.fake.branch(REPO, &row.base).expect("landing branch");
    for (path, bytes) in files {
        head = world.worker_commit(head, path, bytes);
    }
    world.run_push(producer, &row.branch, head, WRITER);
    if let Some(ci) = ci.into() {
        status(world, head, ci);
    }
    let tasks::Contract::Change { connector, kind, .. } = live_task(world, producer.task).contract else {
        panic!("a producer delivers a change")
    };
    finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            connector,
            kind,
            resource: forge_top::tag(row.repository.forge, row.repository.repository),
            title: tasks::ChangeTitle::new(row.title),
            words: b"Pushed the update.".as_slice().into(),
        },
    );
    head
}

pub(super) fn reviewer(world: &mut World, task: u64, next: usize, expected: &[u8]) -> engine::Assignment {
    let run = next_assignment(world, next);
    assert_eq!(live_task(world, run.task).requester, tasks::Party::Task(task));
    assert!(matches!(live_task(world, run.task).contract, tasks::Contract::Verdict { .. }));
    assert_eq!(run.run.policy.instructions.as_ref(), expected);
    run
}

pub(super) fn approve(world: &mut World, run: &engine::Assignment) {
    finish_run(
        world,
        run,
        tasks::TaskResult::Verdict { code: 1, fields: Box::new([]), words: b"Approved".as_slice().into() },
    );
}

pub(super) fn floor_words(world: &World) -> Box<[u8]> {
    test_access::core(world.root.test_engine()).charter(4).expect("deployment reviewer").policy.instructions.clone()
}

pub(super) fn landed(world: &mut World, task: u64) {
    until(world, &format!("change T{task} landing"), |world| {
        matches!(change_row(world, task).change.state, State::Landed { .. }).then_some(())
    });
}

fn land_method(
    world: &mut World,
    goal: &engine::Assignment,
    call: u64,
    way_path: &[u8],
    files: &[(&[u8], &[u8])],
) -> forge_top::DotTemperRevision {
    let old = revision(world).number;
    let task = delegate_change(world, goal, call, b"Update the repository's ways");
    let row = live_task(world, task);
    assert_eq!((row.work, &row.recipe), (0, &None));
    let producer = producer_for(world, task);
    let at = world.assigned.len();
    let reads = world.forge_reads.as_ref().expect("forge reads").len();
    let writes = world.writes.len();
    let head = produce(world, task, &producer, files, raw::Check::Passed);
    let floor = floor_words(world);
    let reviewer = reviewer(world, task, at, &floor);
    let row = change_row(world, task);
    assert!(row.way_policy.is_none());
    assert_eq!(row.change.gates.iter().map(|gate| gate.number).collect::<Vec<_>>(), [1]);
    approve(world, &reviewer);
    world.approve_temper_dir(task);
    landed(world, task);
    let head = translate::commit(head);
    assert!(
        world.forge_reads.as_ref().expect("forge reads")[reads..].iter().any(|(_, read)| {
            matches!(read, Read::File { path, head: at, .. } if *at == head && path.as_ref() == way_path)
        }),
        "the proposed head's way was read by the pre-landing check"
    );
    assert!(
        world.writes[writes..].iter().any(|write| matches!(write, ForgeWrite::Merge { head: at, .. } if *at == head))
    );
    assert!(change_row(world, task).temper_dir_fault.is_none());
    let tip = translate::commit(goal_branch::branch_tip(world, MAIN));
    until(world, "the landed home revision", |world| {
        world.root.project_temper_revision(PROJECT).filter(|row| row.number > old && row.commit == Some(tip)).cloned()
    })
}

fn assert_recipe(world: &World, task: u64, root: u64, recipe: &[u8]) {
    let row = live_task(world, task);
    assert_eq!((row.work, row.recipe.as_deref()), (root, Some(recipe)));
}

fn change_parameter(world: &World, task: u64) -> &[u8] {
    live_task(world, task)
        .spec
        .parameters
        .iter()
        .find_map(|parameter| match parameter {
            tasks::Parameter::Bytes { name: 21, value } => Some(value.as_ref()),
            _ => None,
        })
        .expect("way-change parameter 21")
}

fn hand_it_over(world: &mut World, legacy: &engine::Assignment, original: &[u8], installed: u64) {
    let request = start_request(w::Command::Change, 95_000, b"Improve the first example");
    let task = start(world, 102, request.clone(), HAND);
    assert_recipe(world, task, task, b"change");
    let old = test_access::core(world.root.test_engine()).work(task).expect("work record").clone();
    assert_eq!(old.revision, installed);
    let parameter = change_parameter(world, task).to_vec();
    assert!(read_change(&parameter).expect("resolved change").landing.up_to_date);
    let producer = producer_for(world, task);
    assert_eq!(producer.run.policy.instructions.as_ref(), BUILD_WORDS);

    let edited =
        std::str::from_utf8(original).expect("stock way text").replace("up_to_date = true", "up_to_date = false");
    let newest = land_method(world, legacy, 103, HAND_PATH, &[(HAND_PATH, edited.as_bytes())]);
    assert_eq!(test_access::core(world.root.test_engine()).work(task), Some(&old));
    let next = start(world, 104, w::StartWork { after: List::from_boxed(Box::new([task])), ..request }, HAND);
    let new_record = test_access::core(world.root.test_engine()).work(next).expect("new work record").clone();
    assert_eq!(new_record.revision, newest.number);
    assert!(!read_change(change_parameter(world, next)).expect("new change").landing.up_to_date);
    assert_eq!(
        application(world, 105, w::Request::MoveWork(w::MoveWork { task })),
        forge_top::WorkOutcome::Moved { revision: newest.number }
    );
    let moved = test_access::core(world.root.test_engine()).work(task).expect("moved work");
    assert_eq!((moved.revision, &moved.source), (newest.number, &new_record.source));
    assert_eq!(
        moved.named(b"change").expect("moved recipe").parameters,
        new_record.named(b"change").expect("new recipe").parameters
    );
    assert_eq!(change_parameter(world, task), parameter, "an existing change keeps its own parameters");
    cancel_task(world, next);

    let at = world.assigned.len();
    let merges = world.merges;
    let head = produce(world, task, &producer, &[(b"examples/first.md", b"A clear example.\n")], raw::Check::Pending);
    until(world, "CI checking the produced head", |world| {
        matches!(change_row(world, task).change.state, State::Checking { head: at } if at == translate::commit(head))
            .then_some(())
    });
    assert_eq!(world.merges, merges, "the head has not passed CI");
    status(world, head, raw::Check::Passed);
    let first = next_assignment(world, at);
    let first_words = first.run.policy.instructions.as_ref();
    let floor = floor_words(world);
    assert!(first_words == floor.as_ref() || first_words == REVIEW_WORDS);
    assert_eq!(live_task(world, first.task).requester, tasks::Party::Task(task));
    let row = change_row(world, task);
    assert_eq!(row.change.gates.len(), 2);
    assert!(row.change.gates.iter().any(|gate| gate.number == 1));
    approve(world, &first);
    let second = reviewer(world, task, at + 1, if first_words == REVIEW_WORDS { &floor } else { REVIEW_WORDS });
    settle(world);
    assert_eq!(world.merges, merges, "green CI and one of the two reviews are not enough");
    approve(world, &second);
    landed(world, task);
    assert_eq!(world.merges, merges + 1);
    let row = change_row(world, task);
    assert_eq!(row.verdicts.iter().filter(|verdict| verdict.status == Status::Passed).count(), 2);
    assert!(row.ci.is_some_and(|ci| ci.head == translate::commit(head) && ci.status == Status::Passed));
}

#[test]
fn a_goal_in_a_way_milestone_waits_for_both_siblings() {
    let mut world = work::method_world(
        work::unadopted(),
        &[
            (b".temper/ways.toml", b"offer = ['milestone']\n[default]\nmilestone = 'milestone'\n"),
            (b".temper/ways/milestone.toml", work::GATHER),
            (work::CHARTER, work::CHARTER_WORDS),
        ],
    );
    let run_spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    hello_goal_worker(&mut world, Token::new(7), 0, run_spend, Box::new([]));
    let gather =
        start(&mut world, 106, start_request(w::Command::Milestone, 200_000, b"Polish the examples"), MILESTONE);

    let mut request = start_request(w::Command::Goal, 40_000, b"Polish the first example");
    request.milestone = Some(gather);
    let at = world.assigned.len();
    let first = start(&mut world, 107, request.clone(), MILESTONE);
    let first_run = next_assignment(&mut world, at);
    assert_eq!(first_run.task, first);

    request.words = b"Polish the second example".as_slice().into();
    let second = start(&mut world, 108, request.clone(), MILESTONE);
    let second_run = next_assignment(&mut world, at + 1);
    assert_eq!(second_run.task, second);

    request.words = b"Review both examples".as_slice().into();
    request.after = List::from_boxed(Box::new([second, first]));
    let task = start(&mut world, 109, request, MILESTONE);
    let row = live_task(&world, task);
    assert_eq!(row.dependencies.as_ref(), &[second, first]);
    assert_eq!(row.waiting_on.as_ref(), &[second, first]);
    settle(&mut world);
    assert!(!world.assigned.iter().any(|run| run.task == task));

    goal_landing::finish_goal(&mut world, &first_run);
    settle(&mut world);
    assert_eq!(live_task(&world, task).waiting_on.as_ref(), &[second]);
    assert!(!world.assigned.iter().any(|run| run.task == task));

    goal_landing::finish_goal(&mut world, &second_run);
    let goal = next_assignment(&mut world, at + 2);
    assert_eq!(goal.task, task);
    assert!(live_task(&world, task).waiting_on.is_empty());
    goal_landing::finish_goal(&mut world, &goal);
    world.close();
}

fn milestone(world: &mut World) {
    // The project asks about tests; the milestone's classes allow the goal to decide.
    super::decided::classes(
        world,
        Classes {
            items: Box::new([Item {
                subject: Subject::Kind(Kind::Tests),
                words: Box::new([]),
                class: Class::Ask,
                act: None,
            }]),
            sets: Box::new([]),
        },
    );
    let mut request = start_request(w::Command::Milestone, 200_000, b"Polish the examples");
    request.approvals =
        Some(List::from_boxed(Box::new([w::WorkApproval { role: 0, people: 1, freshness: w::WorkFreshness::Clean }])));
    let gather = start(world, 106, request, MILESTONE);
    let mut request = start_request(w::Command::Goal, 95_920, b"Polish the second example");
    request.milestone = Some(gather);
    let at = world.assigned.len();
    let task = start(world, 107, request, MILESTONE);
    assert_recipe(world, task, gather, b"goal");
    assert_eq!(live_task(world, task).requester, tasks::Party::Task(gather));
    let goal = next_assignment(world, at);
    assert_eq!(goal.task, task);
    assert_eq!(goal.run.policy.instructions.as_ref(), GOAL_WORDS);
    let branch = format!("temper/{gather}/g{task}");

    let answer = world.scripted_call(
        &goal,
        108,
        Tool::Decided(forge_top::DecidedCall {
            kind: Kind::Tests,
            question: b"Which test should cover the example?".as_slice().into(),
            options: Box::new([b"Focused".as_slice().into(), b"Broad".as_slice().into()]),
            took: 0,
            why: b"It covers the changed example.".as_slice().into(),
            paths: Box::new([]),
            under: 0,
            answers: None,
        }),
    );
    assert!(matches!(answer, engine::CallAnswer::Decided { took: Some(words), reach: Some(reach), feedback: None, }
        if words.as_ref() == b"Focused" && reach.decided()));

    let child = delegate_change(world, &goal, 109, b"Revise the example on the goal branch");
    assert_recipe(world, child, gather, b"change");
    assert_eq!(change_row(world, child).base.as_ref(), branch.as_bytes());
    let child_rule = read_change(change_parameter(world, child)).expect("recipe for the child change");
    assert!(child_rule.landing.approvals.is_empty(), "the override applies to base landings only");
    let producer = producer_for(world, child);
    produce(world, child, &producer, &[(b"examples/second.md", b"A second clear example.\n")], raw::Check::Passed);
    landed(world, child);
    let tip = goal_branch::branch_tip(world, branch.as_bytes());
    status(world, tip, raw::Check::Passed);

    assert_unreachable_recipe_refused(world, &goal);
    land_goal_branch(world, &goal, branch.as_bytes());
    // Retire the gathering too: this story ends after its last goal.
    let _ = milestones::ask(
        world,
        111,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            jig_domain_contract::ops::Op::Cancel {
                task: gather,
                reason: b"Milestone delivered".as_slice().into(),
                grace: None,
            },
        ),
    );
    wait_ended(world, gather);
}

fn land_goal_branch(world: &mut World, goal: &engine::Assignment, branch: &[u8]) {
    let at = world.assigned.len();
    finish_run(world, goal, tasks::TaskResult::Report { words: b"The second example is ready.".as_slice().into() });
    let closer = until(world, "the goal's closer", |world| {
        world.store.rows.values().find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::Closer(row) if row.goal == goal.task => Some(row.task),
                _ => None,
            },
            Record::Core(_) => None,
        })
    });
    let landing = wait_landing(world, closer);
    let row = change_row(world, landing);
    assert_eq!((row.branch.as_ref(), row.base.as_ref()), (branch, MAIN));
    let policy = row.way_policy.expect("the closer takes the goal recipe");
    let work = test_access::core(world.root.test_engine()).work(goal.task).expect("jig's recorded work");
    assert_eq!(policy.way.as_ref(), Some(&work.name));
    assert_eq!(policy.priority, None, "the holder's priority stays on the goal");
    assert_eq!(
        policy.share,
        Some(forge_top::change_way::ChangeShare {
            alone: true,
            with: None,
            at_most: None,
            combine: Some(forge_top::change_way::LandingCombine::Squash),
        })
    );
    assert_eq!(
        policy.landing.approvals.as_ref(),
        &[forge_top::settings::RuleApproval { role: 0, people: 1, freshness: forge_top::JudgeFreshness::Clean }]
    );
    let floor = floor_words(world);
    let reviewer = reviewer(world, landing, at, &floor);
    let merges = world.merges;
    approve(world, &reviewer);
    settle(world);
    assert_eq!(world.merges, merges, "a green head and floor approval still need the owner");
    post_approval_read(world, landing, OWNER);
    landed(world, landing);
    assert_eq!(world.merges, merges + 1);
    wait_ended(world, goal.task);
    assert!(matches!(
        goal_landing::ended(world, goal.task).expect("goal ended").phase,
        tasks::Phase::Ended(tasks::Ending::Done(_))
    ));
}

fn assert_unreachable_recipe_refused(world: &mut World, goal: &engine::Assignment) {
    let allocated = world.root.deployment().tasks;
    let completion = live_task(world, goal.task).turn + 1;
    let errors = world.call_errors.len();
    let event = world.protocol.call(
        Token::new(7),
        goal.task,
        goal.attempt,
        110,
        engine::Call {
            completion,
            position: 1,
            tool: Tool::Goal {
                work: engine::RoleWork::default(),
                recipe: Some(b"build".as_slice().into()),
                words: b"Start a nested goal".as_slice().into(),
                advisor: false,
                agree: false,
            },
        },
    );
    world.send(event);
    let refusal = until(world, "an unreachable recipe's refusal", |world| {
        world.call_errors.get(errors).map(|error| String::from_utf8(error.text.to_vec()).expect("refusal text"))
    });
    assert_eq!(world.root.deployment().tasks, allocated, "no delegation along the missing edge");
    assert!(
        refusal.contains("in way `milestone`") && refusal.contains("can start: none"),
        "goal edge refusal: {refusal}"
    );
}
