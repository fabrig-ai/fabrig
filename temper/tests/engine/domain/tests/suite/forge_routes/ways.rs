//! The same home before and after it lands its ways (temper/docs/design/domain/ways/README.md, 12).
mod areas;
#[path = "ways/triager.rs"]
mod triager;

use super::approval_identity::{post_approval_read, settle};
use super::goal_closer::{wait_ended, wait_landing};
use super::goal_closes::hello_goal_worker;
use super::goal_landing::{finish_run, status};
use super::light_rules::{approve_review_gate, change_row};
use super::reviews::{next_assignment, producer_for};
use super::work::use_tools::assert_role_work;
use super::*;
use engine::Tool;
use jig_domain_core::{
    documents::{Watched, Window},
    test_access,
};
use skein_forge::api::{Read, Write as ForgeWrite};
use skein_lib::List;
use temper_client_protocol_wire::{self as wire, v1 as w};
use temper_engine_domain_boundary::WaysBatchRead;
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change::{State, Status};
use temper_engine_domain_reporting::way_pages::batch::Composed;
use temper_engine_domain_world::starting::words_documents_way;
use temper_engine_service_vocabulary::{family, forges::Forges};
use temper_protocol_reaches::Kind;
use temper_protocol_temper_dir::{read_change, stock_ways};

const PROJECT: u32 = 1;
const OWNER: u64 = 7;
const WRITER: u64 = 2;
const STEPS: u32 = 1000;
const MAIN: &[u8] = b"main";
const REPO: &[u8] = b"org/repo";
const HAND: &[u8] = b"change";
const LAND: &[u8] = b"land";
const DELIVER: &[u8] = b".temper/hooks/deliver";
const MILESTONE: &[u8] = b"milestone";
const WAYS_PATH: &[u8] = b".temper/ways.toml";
const WATCH: Token = Token::new(900);
const HAND_PATH: &[u8] = b".temper/ways/change.toml";
const SECOND_OPINION_PATH: &[u8] = b".temper/ways/second-opinion.toml";
const SECOND_OPINION_DEFAULTS: &[u8] = br#"offer = ["second-opinion"]
default = "second-opinion"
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
const OFFER: &[u8] = b"offer = ['change', 'milestone']\ndefault = 'change'\n";
const BUILD_WORDS: &[u8] = b"Build the examples as described in this project.";
const REVIEW_WORDS: &[u8] = b"Review the examples against this project's requirements.";
const SAFETY_WORDS: &[u8] = b"Review changes to how this project handles data.";
const GOAL_WORDS: &[u8] = b"Plan the examples and delegate the updates.";

#[test]
fn a_home_lands_its_ways_and_runs_work_by_them() {
    // The setup commit and six landings keep seventeen commits in the peer.
    let mut world = configured_world_with_storage(&goal_branch::stock_defaults(), Some(17));
    // Start before the first method, not with the fixture's home landing file.
    let base = world.main_tip();
    let tip = fake::commit_tree(&mut world.fake, &world.fake_env.limits, Some(base), None, Box::new([]), b"Empty home")
        .expect("an empty home tree");
    assert_eq!(
        world.external(OWNER, raw::Op::Git(raw::Git::Push { branch: MAIN.into(), commit: tip, expected: Some(base) })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    let mut world = home(world);
    let before = revision(&world);
    assert!(!before.method);
    let editor = home_editor(&mut world);

    let hand = stock_way(HAND);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let goal = charter(b"goal", GOAL_WORDS);
    let sharing_milestone = words_documents_way(MILESTONE)
        .replace("[tasks.goal]", "[tasks.goal]\npriority = 6\nshare = { alone = true, combine = 'squash' }");
    let installed = land_method(
        &mut world,
        &editor,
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
        test_access::core(world.root.test_engine()).work(editor.task).is_none(),
        "the standing role hasn't become work"
    );

    hand_it_over(&mut world, &editor, hand, installed.number);
    park_chat(&mut world, &editor);
    milestone(&mut world);
    world.close();
}

#[test]
fn a_home_landing_redraws_the_watched_offer_in_order() {
    const CHAT: &[u8] =
        b"[chat]\nexecutor = { agent = 'goal' }\ncontract = 'report'\nholds = ['copy']\nconversation = true\n";
    let mut world = world();
    let goal = home_editor(&mut world);
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    let plan = charter(b"goal", GOAL_WORDS);
    let first = land_method(
        &mut world,
        &goal,
        101,
        WAYS_PATH,
        &[
            (WAYS_PATH, &[b"offer = ['milestone', 'change', 'land']\n".as_slice(), CHAT].concat()),
            (HAND_PATH, stock_way(HAND)),
            (b".temper/ways/land.toml", stock_way(LAND)),
            (b".temper/ways/milestone.toml", stock_way(MILESTONE)),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/reviewer.md", &review),
            (b".temper/charters/goal.md", &plan),
        ],
    );
    park_chat(&mut world, &goal);
    world.oracle_settle();
    let initial = watch_ways(&mut world);
    let [milestone, hand, land] = initial.offered.as_ref() else { panic!("three ways, not a row for chat") };
    assert_eq!((milestone.name.as_ref(), hand.name.as_ref(), land.name.as_ref()), (MILESTONE, HAND, LAND));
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
    let delegated = hand.path.as_ref().unwrap();
    assert_eq!(delegated.stops[0].words.as_ref(), b"you talk");
    assert_eq!(delegated.stops[1].words.as_ref(), b"build");
    let before = land.path.as_ref().unwrap();
    assert_eq!(before.stops[2].words.as_ref(), b"you accept");
    let made = &before.stops[1];
    // The stop names the project's chat charter; its only fact is the effective model.
    assert_eq!(made.card.name.as_ref(), b"goal");
    let [model] = made.card.facts.as_ref() else { panic!("only the chat's model is shown") };
    assert_eq!((model.label.as_ref(), model.value.as_ref()), (b"Model".as_slice(), "gpt-6.1-sol · high".as_bytes()));

    // A landing made directly on the forge is seen by the home's method poll.
    // There is no CI file and thus no repository-file poll to mark this watch.
    fake::advance(
        &mut world.fake,
        &world.fake_env,
        REPO,
        MAIN,
        WAYS_PATH,
        &[b"offer = ['land']\n".as_slice(), CHAT].concat(),
        OWNER,
    )
    .expect("land a change to the offer");
    let tip = fake::advance(&mut world.fake, &world.fake_env, REPO, MAIN, DELIVER, b"not read", OWNER)
        .expect("land a delivery hook");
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
    assert_handed_preview(&mut world, before, &updated);
    world.close();
}

fn assert_handed_preview(world: &mut World, before: &engine::ways::Path, document: &engine::ways::WaysDocument) {
    let [row] = document.offered.as_ref() else { panic!("only Land remains") };
    assert_eq!(row.name.as_ref(), LAND);
    let path = row.path.as_ref().expect("Land draws a path");
    assert_eq!(
        path.stops[..4].iter().map(|stop| stop.words.as_ref()).collect::<Vec<_>>(),
        [b"you talk".as_slice(), b"it makes", b"check", b"you accept"]
    );
    assert_eq!(path.stops[1].card.line.as_deref(), Some(b"The agent makes the change in its own copy.".as_slice()));
    assert_eq!(&before.stops[..2], &path.stops[..2]);
    assert_eq!(&before.stops[2..], &path.stops[3..]);
    assert_eq!(
        document.gallery.iter().find(|row| row.name.as_ref() == LAND).and_then(|row| row.path.as_ref()),
        Some(path)
    );
    let batch = preview(world, &[LAND], None, &[]).expect("the batch draws Land");
    assert!(batch.faults.is_empty());
    assert_eq!(batch.ways.as_ref(), core::slice::from_ref(row));
}

#[test]
fn an_unread_home_has_no_offered_ways() {
    let mut world = unread_home();
    let document = watch_ways(&mut world);
    assert!(document.offered.is_empty());
    assert_eq!(document.own.repository.as_deref(), Some(REPO));
    assert!(document.may_change);
    world.close();
}

pub(super) fn watch_ways(world: &mut World) -> engine::ways::WaysDocument {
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
    let editor = home_editor(&mut world);
    let build = charter(b"implementer", BUILD_WORDS);
    let safety = charter(b"reviewer", SAFETY_WORDS);
    land_method(
        &mut world,
        &editor,
        101,
        SECOND_OPINION_PATH,
        &[
            (b".temper/ways.toml", SECOND_OPINION_DEFAULTS),
            (SECOND_OPINION_PATH, SECOND_OPINION),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/safety.md", &safety),
        ],
    );
    park_chat(&mut world, &editor);

    let floor = floor_words(&world);
    for (key, path, needs_safety) in [(102, b"src/example.rs".as_slice(), true), (103, b"docs/example.md", false)] {
        let request = start_request(95_000, b"Improve the example");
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
                    raised: Box::new([]),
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
    // Test sharing by charter bytes with an uncapped review
    // (temper/docs/design/domain/forge/change/review-rounds.md, 1-2).
    let hand = std::str::from_utf8(stock_way(HAND)).expect("stock way text").replace("\nmax_verdicts = 1\n", "\n");
    let edited_way = hand.replace("agent = \"reviewer\"", "agent = \"edited-reviewer\"");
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
            (b".temper/ways.toml", b"offer = ['change', 'edited-review']\n"),
            (HAND_PATH, hand.as_bytes()),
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
        let mut request = start_request(95_000, b"Improve the example");
        request.way = Some(way.into());
        let task = start(&mut world, key, request, way);
        let path = world.work_path(task, party, None).expect("work path");
        let reviews: Vec<_> =
            path.stops.into_vec().into_iter().filter(|stop| stop.step == Step::Review).map(|stop| stop.opens).collect();
        assert_eq!(reviews, expected);
    }
    world.close();
}

pub(super) fn configured_world() -> World {
    configured_world_with(&goal_branch::stock_defaults())
}

fn configured_world_with(defaults: &jig_domain_core::settings::Defaults) -> World {
    configured_world_with_storage(defaults, None)
}

fn configured_world_with_storage(defaults: &jig_domain_core::settings::Defaults, forge_commits: Option<u32>) -> World {
    let mut world = World::configured_stock_limits_with(
        defaults,
        &stock::box_model(),
        &temper_engine_domain_world::forge_routes::box_limits(),
        StoryLimits {
            settings_owner: Some(forge_top::user_key(1, OWNER)),
            forge_commits,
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
                pull_request: true,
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

pub(super) fn world() -> World {
    home(configured_world())
}

fn home(mut world: World) -> World {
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

fn home_editor(world: &mut World) -> engine::Assignment {
    let ask = world.standing(PROJECT, 14, 95_000, b"Adopt the repository's ways");
    let editor = assigned_chat(world, 100, ask);
    let row = live_task(world, editor.task);
    assert_eq!((row.work, &row.recipe), (0, &None));
    assert!(test_access::core(world.root.test_engine()).work(editor.task).is_none());
    editor
}

pub(super) fn stock_way(name: &[u8]) -> &'static [u8] {
    stock_ways().iter().find(|way| way.name == name).expect("stock way").text
}

pub(super) fn charter(settings: &[u8], words: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::concat(&[b"+++\nsettings = '", settings, b"'\n+++\n", words, b"\n"])
}

fn revision(world: &World) -> forge_top::DotTemperRevision {
    world.root.project_temper_revision(PROJECT).expect("home revision").clone()
}

pub(super) fn until<T>(world: &mut World, what: &str, observed: impl Fn(&World) -> Option<T>) -> T {
    for _ in 0..STEPS {
        if let Some(value) = observed(world) {
            return value;
        }
        world.tick();
    }
    panic!("did not observe {what}; call errors: {:?}", world.call_errors);
}

pub(super) fn send_application(
    world: &mut World,
    key: u8,
    scope: people::ApplicationScope,
    request: &w::Requesting,
) -> Token {
    let tag = Token::new(u64::from(key));
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        jig_protocol_engine_clients::ToApplication::Request {
            reply_to: ReplyTo::new(tag),
            sign_in: world.signed_in.expect("owner signed in"),
            key: [key; 16],
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            scope,
            record: wire::requesting(request),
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
    tag
}

pub(super) fn application(world: &mut World, key: u8, request: w::Request) -> forge_top::WorkOutcome {
    let scope = if matches!(request, w::Request::MoveWork(_)) {
        people::ApplicationScope::Deployment
    } else {
        people::ApplicationScope::Project(PROJECT)
    };
    let tag = send_application(world, key, scope, &w::Requesting { request });
    let answer = until(world, "a work answer", |world| {
        world.work_answers.as_ref()?.iter().find_map(|(token, answer)| (*token == tag).then(|| answer.clone()))
    });
    let engine::ApplicationAnswer::Work(outcome) = answer else { panic!("work answer: {answer:?}") };
    outcome
}

pub(super) fn start_request(budget: u64, words: &[u8]) -> w::StartWork {
    w::StartWork {
        project: PROJECT,
        way: None,
        words: words.into(),
        repository: None,
        into: None,
        from: None,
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

fn delegate_change(world: &mut World, run: &engine::Assignment, number: u64, words: &[u8]) -> u64 {
    let call = engine::ChangeCall::words(words.into(), Some(REPO.into()));
    let tool =
        Tool::Start { batch: Box::new([engine::StartCall { wake_mark: false, call, advisor: None, agree: None }]) };
    work::use_tools::delegated(world, run, number, tool)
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
    produce_head(world, task, producer, head, ci.into());
    head
}

pub(super) fn produce_head(
    world: &mut World,
    task: u64,
    producer: &engine::Assignment,
    head: u64,
    ci: Option<raw::Check>,
) {
    let row = change_row(world, task);
    world.run_push(producer, &row.branch, head, WRITER);
    if let Some(ci) = ci {
        status(world, head, ci);
    }
    let tasks::Contract::Change { connector, kind, .. } = live_task(world, producer.task).contract else {
        panic!("a producer delivers a change")
    };
    finish_run(
        world,
        producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            connector,
            kind,
            resource: forge_top::tag(row.repository.forge, row.repository.repository),
            title: tasks::ChangeTitle::new(row.title),
            words: b"Pushed the update.".as_slice().into(),
        },
    );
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
        tasks::TaskResult::Verdict {
            raised: Box::new([]),
            code: 1,
            fields: Box::new([]),
            words: b"Approved".as_slice().into(),
        },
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
    editor: &engine::Assignment,
    call: u64,
    way_path: &[u8],
    files: &[(&[u8], &[u8])],
) -> forge_top::DotTemperRevision {
    let task = delegate_change(world, editor, call, b"Update the repository's ways");
    assert_role_work(world, editor.task, task, HAND);
    land_method_change(world, task, way_path, files, None)
}

fn land_method_change(
    world: &mut World,
    task: u64,
    way_path: &[u8],
    files: &[(&[u8], &[u8])],
    project_review: Option<&[u8]>,
) -> forge_top::DotTemperRevision {
    let old = revision(world).number;
    let producer = producer_for(world, task);
    let at = world.assigned.len();
    let reads = world.forge_reads.as_ref().expect("forge reads").len();
    let writes = world.writes.len();
    let head = produce(world, task, &producer, files, raw::Check::Passed);
    let floor = floor_words(world);
    reviewer(world, task, at, &floor);
    let row = change_row(world, task);
    let named = way_gate_number(0);
    // The deployment floor stays independent of the capped named review
    // (temper/docs/design/domain/forge/change/review-rounds.md, 2).
    assert_eq!(row.change.gates.iter().map(|gate| gate.number).collect::<Vec<_>>(), [1, named]);
    approve_review_gate(world, task, 1);
    reviewer(world, task, at + 1, project_review.unwrap_or(&floor));
    approve_review_gate(world, task, named);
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

fn hand_it_over(world: &mut World, editor: &engine::Assignment, original: &[u8], installed: u64) {
    let request = start_request(95_000, b"Improve the first example");
    let task = start(world, 102, request.clone(), HAND);
    assert_recipe(world, task, task, b"change");
    let owner = test_access::core(world.root.test_engine())
        .people
        .sign_in_person(world.signed_in.expect("owner sign-in"))
        .expect("owner");
    let recorded = world.work_path(task, owner, None).expect("the directly started work's own path");
    assert_eq!(recorded.stops[0].words.as_ref(), b"you ask");
    assert_eq!(recorded.stops[1].words.as_ref(), b"produce");
    assert_eq!(recorded.stops[2].words.as_ref(), b"check");
    let old = test_access::core(world.root.test_engine()).work(task).expect("work record").clone();
    assert_eq!(old.revision, installed);
    let parameter = change_parameter(world, task).to_vec();
    assert!(read_change(&parameter).expect("resolved change").landing.up_to_date);
    let producer = producer_for(world, task);
    assert_eq!(producer.run.policy.instructions.as_ref(), BUILD_WORDS);

    let edited =
        std::str::from_utf8(original).expect("stock way text").replace("up_to_date = true", "up_to_date = false");
    let edit = delegate_change(world, editor, 103, b"Update the repository's ways");
    assert_role_work(world, editor.task, edit, HAND);
    let newest = land_method_change(world, edit, HAND_PATH, &[(HAND_PATH, edited.as_bytes())], Some(REVIEW_WORDS));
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
            (b".temper/ways.toml", b"offer = ['milestone']\ndefault = 'milestone'\n"),
            (b".temper/ways/milestone.toml", work::GATHER),
            (work::CHARTER, work::CHARTER_WORDS),
        ],
    );
    let run_spend = jig_domain_core::test_access::core(world.root.test_engine()).authority.rules().maximum_run_spend;
    hello_goal_worker(&mut world, Token::new(7), 0, run_spend, Box::new([]));
    let gather = start(&mut world, 106, start_request(200_000, b"Polish the examples"), MILESTONE);

    let mut request = start_request(40_000, b"Polish the first example");
    request.into = Some(gather);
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
    super::decided::set_project_reaches(world, PROJECT, b"[defaults.reaches]\ntests = 'ask'\n", false);
    let mut request = start_request(200_000, b"Polish the examples");
    request.way = Some(MILESTONE.into());
    request.approvals =
        Some(List::from_boxed(Box::new([w::WorkApproval { role: 0, people: 1, freshness: w::WorkFreshness::Clean }])));
    let gather = start(world, 106, request, MILESTONE);
    let mut request = start_request(148_632, b"Polish the second example");
    request.into = Some(gather);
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
    let at = world.assigned.len();
    let head =
        produce(world, child, &producer, &[(b"examples/second.md", b"A second clear example.\n")], raw::Check::Passed);
    // The milestone's change names no gate, and the explicit deployment gate covers only main.
    assert!(change_row(world, child).change.gates.is_empty());
    landed(world, child);
    let row = change_row(world, child);
    assert!(row.verdicts.is_empty() && row.delegate.is_none());
    assert_eq!(row.ci.map(|ci| (ci.head, ci.status)), Some((translate::commit(head), Status::Passed)));
    assert_eq!(world.assigned.len(), at, "the milestone's change lands without assigning a reviewer");
    let tip = goal_branch::branch_tip(world, branch.as_bytes());
    status(world, tip, raw::Check::Passed);

    assert_unreachable_recipe_refused(world, &goal);
    land_goal_branch(world, &goal, branch.as_bytes());
    // Retire the gathering too: this story ends after its last goal.
    world.renew_sign_in();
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
    finish_run(
        world,
        goal,
        tasks::TaskResult::Report { raised: Box::new([]), words: b"The second example is ready.".as_slice().into() },
    );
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
    let completion = live_task(world, goal.task).turn() + 1;
    let errors = world.call_errors.len();
    let event = world.protocol.call(
        Token::new(7),
        goal.task,
        goal.attempt,
        110,
        engine::Call {
            completion,
            position: 1,
            tool: Tool::Start {
                batch: Box::new([engine::StartCall {
                    wake_mark: false,
                    call: engine::ChangeCall {
                        recipe: Some(b"build".as_slice().into()),
                        ..engine::ChangeCall::words(b"Start an unreachable recipe".as_slice().into(), None)
                    },
                    advisor: None,
                    agree: None,
                }]),
            },
        },
    );
    world.send(event);
    let refusal = until(world, "an unreachable recipe's refusal", |world| {
        world.call_errors.get(errors).map(|error| String::from_utf8(error.text.to_vec()).expect("refusal text"))
    });
    assert_eq!(world.root.deployment().tasks, allocated, "no delegation along the missing edge");
    assert_eq!(refusal, "in way `milestone`, name one of the recipes this task can start: change");
}

const HOTFIX: &[u8] = b"hotfix";
const GOAL_CHARTER_PATH: &[u8] = b".temper/charters/goal.md";
const MILESTONE_PATH: &[u8] = b".temper/ways/milestone.toml";
const BATCH_READ: ReplyTo = ReplyTo::new(Token::new(0x7001));
const BATCH_OFFER: &[&[u8]] = &[HAND, MILESTONE, HOTFIX];
const COMPOSED_BATCH_KEYS: &[u8] = b"offer = [\"change\", \"milestone\", \"hotfix\"]\n";

fn hotfix() -> temper_protocol_ways::GalleryFile {
    let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == HOTFIX).expect("gallery hotfix");
    let [file] = entry.files else { panic!("the hotfix only adds its way's file") };
    *file
}

const BATCH_HOME_KEYS: &[u8] = b"offer = [\"change\", \"milestone\"]\ndefault = \"change\"\n";
const IMPLEMENTER_PATH: &[u8] = b".temper/charters/implementer.md";
const REVIEWER_PATH: &[u8] = b".temper/charters/reviewer.md";
const SECOND: &[u8] = b"second-opinion";
const SECOND_CHARTER_PATH: &[u8] = b".temper/charters/data-safety-reviewer.md";

fn batch_home() -> World {
    batch_home_with(&[])
}

pub(super) fn batch_files() -> [(&'static [u8], Box<[u8]>); 6] {
    [
        (WAYS_PATH, BATCH_HOME_KEYS.into()),
        (HAND_PATH, stock_way(HAND).into()),
        (MILESTONE_PATH, words_documents_way(MILESTONE).into_bytes().into_boxed_slice()),
        (IMPLEMENTER_PATH, charter(b"implementer", BUILD_WORDS)),
        (REVIEWER_PATH, charter(b"reviewer", REVIEW_WORDS)),
        (GOAL_CHARTER_PATH, charter(b"goal", GOAL_WORDS)),
    ]
}

fn batch_home_with(extra: &[(&[u8], &[u8])]) -> World {
    let mut world = world();
    let goal = home_editor(&mut world);
    let held = batch_files();
    let mut files: Vec<_> = held.iter().map(|(path, text)| (*path, text.as_ref())).collect();
    files.extend_from_slice(extra);
    land_method(&mut world, &goal, 101, HAND_PATH, &files);
    park_chat(&mut world, &goal);
    super::tiers::sign_in(&mut world);
    world.oracle_settle();
    world
}

pub(super) fn compose(
    world: &mut World,
    offer: &[&[u8]],
    default: Option<&[u8]>,
    files: &[(&[u8], &[u8])],
) -> Composed {
    world
        .root
        .test_compose_ways_batch(
            &world.env,
            WaysBatchRead {
                project: PROJECT,
                offer: offer.iter().map(|name| Box::from(*name)).collect(),
                default: default.map(Box::from),
                files: files
                    .iter()
                    .map(|&(path, bytes)| forge_top::DotTemperFile { path: path.into(), bytes: bytes.into() })
                    .collect(),
            },
        )
        .expect("the batch composes over the home's retained tree")
}

pub(super) fn preview(
    world: &mut World,
    offer: &[&[u8]],
    default: Option<&[u8]>,
    files: &[(&[u8], &[u8])],
) -> Result<Box<engine::WaysBatchAnswer>, jig_domain_core::reads::Why> {
    use jig_domain_core::reads::Answer;
    let read = w::Read::WaysBatch(w::WaysBatchRead {
        project: PROJECT,
        offer: List::from_boxed(offer.iter().map(|name| Box::from(*name)).collect()),
        default: default.map(Box::from),
        files: List::from_boxed(
            files.iter().map(|&(path, text)| w::BatchFile { path: path.into(), text: text.into() }).collect(),
        ),
    });
    let event = family::to_root(
        &jig_protocol_config::Directories::working(),
        jig_protocol_engine_clients::ToApplication::Read {
            reply: BATCH_READ,
            sign_in: world.signed_in.expect("reader signed in"),
            family: wire::FORGE,
            version: wire::CLIENT_VERSION,
            record: wire::reading(&w::Reading { read }),
            scope: people::ApplicationScope::Project(PROJECT),
            window: Window { rows: 1, after: None },
        },
        &Forges::with_capacity(0),
        None,
        &family::Deployment { welcome: false, owned: false, program_login: None, push: None },
        None,
        &w::CEILINGS,
    )
    .expect("route the project read");
    let index = world.ways_batches.len();
    let refusals = world.reads.len();
    world.send(event);
    until(world, "one batch answer", |world| {
        if let Some((reply, answer)) = world.ways_batches.get(index) {
            assert_eq!(*reply, BATCH_READ);
            return Some(Ok(answer.clone()));
        }
        if let Some((reply, Answer::None(why))) = world.reads.get(refusals) {
            assert_eq!(*reply, BATCH_READ);
            return Some(Err(*why));
        }
        None
    })
}

#[test]
fn a_batch_draws_over_the_landed_method_without_saving() {
    use forge_top::{CopyExitKind, CopyExitTake};
    use temper_engine_domain_translate::project_ways;
    use temper_protocol_ways::{read_way, read_ways_toml};

    let mut world = batch_home();
    watch_ways(&mut world);
    world.oracle_settle();
    let previous = revision(&world);
    let watches = world.ways_documents.len();
    let commits = world.store.header().commits;
    let assigned = world.assigned.len();
    let file = hotfix();
    let answer = preview(&mut world, BATCH_OFFER, None, &[(file.path, file.text)]).unwrap();

    let inputs = world.ways_inputs(PROJECT, world.signed_in.unwrap()).unwrap();
    let catalogue = read_ways_toml(COMPOSED_BATCH_KEYS).unwrap();
    let forge = world.root.forge();
    let sources: Vec<_> = previous.files.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref())).collect();
    let charters = forge_top::project_charters(&sources);
    let reviewer = forge.deployment_charters().reviewer.as_ref();
    let preview_inputs = project_ways::Preview { delivery_hook: false, facts: None };
    let drawn = |name, text| {
        project_ways::way_row(&read_way(name, text).unwrap(), &catalogue, reviewer, &charters, &inputs, preview_inputs)
    };
    assert_eq!(
        answer.ways.as_ref(),
        [
            drawn(HAND, stock_way(HAND)),
            drawn(MILESTONE, words_documents_way(MILESTONE).as_bytes()),
            drawn(HOTFIX, file.text)
        ]
    );
    assert!(answer.faults.is_empty());
    let exits: Vec<_> = answer.exits.iter().map(|exit| (exit.name.as_ref(), exit.kind, exit.takes.as_ref())).collect();
    let takes = [CopyExitTake::Words, CopyExitTake::Documents];
    assert_eq!(
        exits,
        [(HAND, CopyExitKind::Delegate, takes.as_slice()), (MILESTONE, CopyExitKind::Delegate, takes.as_slice())]
    );
    let record = family::forge_read(engine::ForgeReadAnswer::WaysBatch(answer), b"", &w::CEILINGS).unwrap();
    assert_eq!(
        wire::decode_ways_batch_answer(&record, &w::CEILINGS).unwrap().ways.len(),
        u32::try_from(BATCH_OFFER.len()).unwrap()
    );
    world.oracle_settle();
    assert_eq!(revision(&world), previous);
    assert_eq!(world.ways_documents.len(), watches, "the active ways subject was not marked");
    assert_eq!(world.store.header().commits, commits, "a preview does not save");
    assert_eq!(world.assigned.len(), assigned, "a preview starts nothing");
    world.close();
}

#[test]
fn a_bad_ways_file_does_not_hide_the_other_paths() {
    let mut world = batch_home();
    let file = hotfix();
    let damaged = [b"extra = true\n".as_slice(), file.text].concat();
    let answer = preview(&mut world, BATCH_OFFER, None, &[(file.path, &damaged)]).unwrap();
    let [hand, milestone, bad] = answer.ways.as_ref() else { panic!("three offered rows") };
    assert!(hand.path.is_some() && milestone.path.is_some());
    assert!(bad.path.is_none());
    assert_eq!(bad.faults.as_ref(), [Box::from(b".temper/ways/hotfix.toml:1: unknown key `extra`".as_slice())]);
    assert!(answer.faults.is_empty());
    world.close();
}

#[test]
fn the_batch_and_landing_judge_the_same_composed_tree() {
    const OFFER_WRONG_DEFAULT: &[u8] = b"offer = [\"change\"]\ndefault = \"missing\"\n";
    let mut world = batch_home();
    let bad_front = [b"+++\nmodel = 'fast'\n+++\n".as_slice(), GOAL_WORDS].concat();
    let answer = preview(&mut world, &[HAND], Some(b"missing"), &[(GOAL_CHARTER_PATH, &bad_front)]).unwrap();
    let expected = [
        b".temper/charters/goal.md:2: unknown key `model`: a charter's file holds words alone; models, tools, wakes and budgets are settings".as_slice(),
        b".temper/ways.toml:2: `default` names `missing`, which `offer` doesn't",
    ];
    assert_eq!(answer.faults.iter().map(AsRef::as_ref).collect::<Vec<_>>(), expected);
    let mut composed = revision(&world);
    for file in &mut composed.files {
        match file.path.as_ref() {
            WAYS_PATH => file.bytes = OFFER_WRONG_DEFAULT.into(),
            GOAL_CHARTER_PATH => file.bytes = bad_front.as_slice().into(),
            _ => {}
        }
    }
    let forge = world.root.forge();
    let judged = forge.judge_temper_revision(&composed, forge.deployment_charters());
    let words: Vec<_> = judged
        .faults
        .iter()
        .map(|fault| {
            let mut measure =
                skein_lib::Writer::measure(usize::try_from(w::CEILINGS.ways_batch_answer_faults_item).unwrap());
            fault.write(&mut measure).unwrap();
            let mut writer = skein_lib::Writer::new(measure.written());
            fault.write(&mut writer).unwrap();
            writer.finish()
        })
        .collect();
    assert_eq!((answer.faults, answer.past), (words.into_boxed_slice(), judged.more));
    world.close();
}

#[test]
fn the_batch_counts_judgement_faults_past_the_sixteenth() {
    use std::fmt::Write as _;

    const RETAINED: u32 = w::CEILINGS.ways_batch_answer_faults;
    let mut world = batch_home();
    let file = hotfix();
    let mut damaged = String::new();
    for i in 0..=RETAINED {
        writeln!(damaged, "unknown{i} = true").unwrap();
    }
    let text = [damaged.as_bytes(), file.text].concat();
    let answer = preview(&mut world, BATCH_OFFER, None, &[(file.path, &text)]).unwrap();
    let hotfix = answer.ways.last().unwrap();
    assert_eq!(hotfix.faults.len(), usize::try_from(RETAINED).unwrap());
    assert_eq!(answer.past, 1);
    world.close();
}

#[test]
fn a_batch_of_direct_starts_has_no_chat_exits() {
    let mut world = batch_home();
    let file = hotfix();
    let answer = preview(&mut world, &[HOTFIX], None, &[(file.path, file.text)]).unwrap();
    assert!(answer.exits.is_empty());
    assert!(answer.faults.is_empty());
    assert!(answer.ways[0].path.is_some());
    world.close();
}

fn assert_written(composed: &Composed, expected: &[(&[u8], &[u8], bool)]) {
    let written = composed.written();
    let actual: Vec<_> =
        written.iter().map(|file| (file.path.as_ref(), file.bytes.as_ref(), composed.stock(&file.path))).collect();
    assert_eq!(actual, expected);
}

#[test]
fn a_first_batch_composes_the_stock_way_and_its_charters() {
    let defaults = goal_branch::stock_defaults();
    let mut world = work::method_world(configured_world_with(&defaults), &[]);
    super::tiers::sign_in(&mut world);
    let answer = preview(&mut world, &[HAND], Some(HAND), &[]).unwrap();
    let [hand] = answer.ways.as_ref() else { panic!("Change is offered") };
    assert!(answer.faults.is_empty() && hand.faults.is_empty(), "{answer:?}");
    assert_eq!(answer.past, 0);
    assert_eq!(hand.name.as_ref(), HAND);
    assert!(hand.path.is_some());
    assert_eq!(answer.exits[0].name.as_ref(), HAND);

    let composed = compose(&mut world, &[HAND], Some(HAND), &[]);
    assert!(composed.first());
    let build = stock_text(&defaults, b"implementer");
    let review = stock_text(&defaults, b"reviewer");
    let keys = b"offer = [\"change\"]\ndefault = \"change\"\n";
    assert_written(
        &composed,
        &[
            (IMPLEMENTER_PATH, &build, true),
            (REVIEWER_PATH, &review, true),
            (WAYS_PATH, keys, false),
            (HAND_PATH, stock_way(HAND), true),
        ],
    );
    world.close();
}

fn stock_text(defaults: &jig_domain_core::settings::Defaults, name: &[u8]) -> Vec<u8> {
    let charter = defaults.charters.iter().find(|row| row.name.as_deref() == Some(name)).expect("stock charter");
    assert!(charter.parts.is_empty());
    let words = std::str::from_utf8(&charter.policy.instructions).expect("stock words are UTF-8");
    [words.trim().as_bytes(), b"\n"].concat()
}

#[test]
fn a_copied_charter_uses_the_same_base_words_as_charter_copy() {
    use jig_domain_contract::{ops::Reasons, settings::CharterPart};
    use jig_domain_core::settings as s;
    // The same instructions and parts used in the ctl charter copy tests.
    const BASE: &[u8] = b"Build it.";
    const COPIED: &[u8] =
        b"Build it.\n\n## part, on: first, words\nTake notes.\n\n## part, on: result\nRead the result.\n";
    let mut defaults = goal_branch::stock_defaults();
    let implementer = defaults.charters.iter_mut().find(|row| row.name.as_deref() == Some(b"implementer")).unwrap();
    let number = implementer.number;
    implementer.policy.instructions = BASE.into();
    implementer.policy.resume = false;
    implementer.parts = Box::new([
        CharterPart { on: Reasons::FIRST.union(Reasons::WORDS), instructions: b"Take notes.".as_slice().into() },
        CharterPart { on: Reasons::RESULT, instructions: b"Read the result.".as_slice().into() },
    ]);
    let mut world = work::method_world(configured_world_with(&defaults), &[]);
    super::tiers::sign_in(&mut world);
    let mut overlay = s::Overlay::empty();
    overlay.instructions = b"Use the box.".as_slice().into();
    overlay.parts = Box::new([CharterPart { on: Reasons::RESULT, instructions: b"Use the log.".as_slice().into() }]);
    super::per_wake::apply(
        &mut world,
        Box::new([s::Item {
            setting: s::Setting::Charter(number),
            edit: s::Edit::Set(s::Value::Overlay(Box::new(overlay))),
        }]),
    );

    let composed = compose(&mut world, &[HAND], None, &[]);
    let written = composed.written();
    let build = written.iter().find(|file| file.path.as_ref() == IMPLEMENTER_PATH).unwrap();
    assert_eq!(build.bytes.as_ref(), COPIED);
    world.close();
}

#[test]
fn the_gallery_supplies_its_own_charter_without_overwriting_held_files() {
    const SUBMITTED: &[u8] = b"+++\nsettings = 'reviewer'\n+++\nReview the new policy.\n";
    let mut world = batch_home();
    let entry = temper_protocol_ways::gallery().iter().find(|entry| entry.name == SECOND).expect("gallery way");
    let [way, charter] = entry.files else { panic!("a way and its own charter") };
    assert_eq!((way.path, charter.path), (SECOND_OPINION_PATH, SECOND_CHARTER_PATH));
    let keys = b"offer = [\"second-opinion\"]\n";
    for (files, text, stock) in
        [([].as_slice(), charter.text, true), ([(SECOND_CHARTER_PATH, SUBMITTED)].as_slice(), SUBMITTED, false)]
    {
        let composed = compose(&mut world, &[SECOND], None, files);
        assert_written(
            &composed,
            &[(SECOND_CHARTER_PATH, text, stock), (WAYS_PATH, keys, false), (way.path, way.text, true)],
        );
        let answer = preview(&mut world, &[SECOND], None, files).unwrap();
        assert!(answer.faults.is_empty() && answer.ways[0].faults.is_empty(), "{answer:?}");
        assert!(answer.ways[0].path.is_some());
    }
    world.close();
}

#[test]
fn a_missing_built_way_or_deployment_charter_adds_nothing() {
    const UNBUILT: &[u8] = b"docs-fast-lane"; // A gallery entry, but not a built way.
    let mut world = batch_home();
    let way = std::str::from_utf8(SECOND_OPINION).unwrap().replace("implementer", "not-deployed");
    let files = [(SECOND_OPINION_PATH, way.as_bytes())];
    let keys = b"offer = [\"docs-fast-lane\", \"second-opinion\"]\n";
    let composed = compose(&mut world, &[UNBUILT, SECOND], None, &files);
    assert_written(&composed, &[(WAYS_PATH, keys, false), (SECOND_OPINION_PATH, way.as_bytes(), false)]);
    let answer = preview(&mut world, &[UNBUILT, SECOND], None, &files).unwrap();
    let [unbuilt, submitted] = answer.ways.as_ref() else { panic!("two offered rows") };
    assert!(unbuilt.path.is_none() && submitted.path.is_none());
    assert_eq!(
        answer.faults.as_ref(),
        [Box::from(
            b".temper/ways.toml:1: `offer` names `docs-fast-lane`, and `.temper/ways/docs-fast-lane.toml` is missing"
                .as_slice(),
        )]
    );
    assert_eq!(
        submitted.faults.as_ref(),
        [Box::from(
            b".temper/ways/second-opinion.toml:7: `not-deployed` has no file: .temper/charters/not-deployed.md"
                .as_slice(),
        )]
    );
    world.close();
}

#[test]
fn only_changed_way_and_catalogue_bytes_are_written_over_an_own_tree() {
    const OTHER: &[(&[u8], &[u8])] = &[
        (b".temper/ci.toml", b"format = 1\n"),
        (b".temper/hooks/deliver", b"#!/bin/sh\nexit 0\n"),
        (b".temper/areas.toml", b"[[areas]]\nname = 'core'\nwords = 'The protocol'\n"),
    ];
    let mut world = batch_home_with(OTHER);
    let retained = revision(&world);
    let commit = retained.commit.expect("a known home");
    assert!(retained.files.iter().any(|file| file.path.as_ref() == OTHER[2].0));
    let offer = &[HAND, MILESTONE];
    let defaults = Some(HAND);
    let unchanged = compose(&mut world, offer, defaults, &[(HAND_PATH, stock_way(HAND))]);
    assert!(!unchanged.first());
    assert_eq!(unchanged.commit(), commit);
    assert!(unchanged.written().is_empty(), "{:?}", unchanged.written());

    let hand = [stock_way(HAND), b"\n# An edited way.\n"].concat();
    let files = [(HAND_PATH, hand.as_slice())];
    let same_catalogue = compose(&mut world, offer, defaults, &files);
    assert_written(&same_catalogue, &[(HAND_PATH, &hand, false)]);
    let new_catalogue = compose(&mut world, &[HAND], Some(HAND), &files);
    assert_written(
        &new_catalogue,
        &[(WAYS_PATH, b"offer = [\"change\"]\ndefault = \"change\"\n", false), (HAND_PATH, &hand, false)],
    );
    world.close();
}

fn unread_home() -> World {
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
    world
}

fn assert_whole_refusal(mut world: World, expected: &[u8]) {
    super::tiers::sign_in(&mut world);
    let answer = preview(&mut world, &[HAND], None, &[]).expect("member reads the whole-batch refusal");
    assert_eq!(answer.faults.as_ref(), [Box::from(expected)]);
    assert!(answer.ways.is_empty());
    assert!(answer.exits.is_empty());
    assert_eq!(answer.past, 0);
    world.close();
}

#[test]
fn a_batch_refuses_whole_without_a_home() {
    assert_whole_refusal(configured_world(), b".temper/: this project has no home repository");
}

#[test]
fn a_batch_refuses_whole_when_its_home_is_unread() {
    assert_whole_refusal(unread_home(), b".temper/: the home's tree isn't read yet");
}

#[test]
fn a_signed_in_outsider_cannot_read_the_batch() {
    const OUTSIDER: u64 = 48;
    let mut world = world();
    world.signed_in = None;
    world.send(engine::Event::Party(engine::PartyInput::SignedIn {
        until: None,
        held: None,
        reply_to: ReplyTo::new(Token::new(OUTSIDER)),
        identity: people::Identity {
            key: forge_top::user_key(1, OUTSIDER),
            login: b"outside".as_slice().into(),
            name: b"Outside".as_slice().into(),
        },
    }));
    world.oracle_settle();
    assert_eq!(preview(&mut world, &[HAND], None, &[]).unwrap_err(), jig_domain_core::reads::Why::Unknown);
    world.close();
}

#[test]
fn a_batch_refuses_a_way_at_thirty_three_stops() {
    const FLOOR_REVIEWS: u32 = 3;
    const OFFERS_WITH_RULES: &[u8] = br#"offer = ["change"]
[[defaults.sets]]
name = "code"
patterns = ["src/**"]
[[defaults.rules]]
sets = ["code"]
approvals = [{ role = 1, people = 1 }]
"#;
    let mut world = configured_world().with_landing_deployment(Box::new([engine::LandingRule {
        sets: Box::default(),
        connector: 1,
        kind: 4,
        enforce: false,
        pattern: authority::Pattern {
            segments: [b"forge".as_slice(), b"forge.example", b"org", b"repo", b"branch"].map(Box::from).into(),
            last: authority::Last::Open(Box::default()),
        },
        ci: false,
        up_to_date: false,
        pull_request: true,
        gates: (1..=FLOOR_REVIEWS)
            .map(|number| engine::Gate { number, blocking: false, freshness: engine::Freshness::Clean })
            .collect(),
        approvals: Box::default(),
    }]));
    let build = charter(b"implementer", BUILD_WORDS);
    let review = charter(b"reviewer", REVIEW_WORDS);
    world = work::method_world(
        world,
        &[
            (WAYS_PATH, OFFERS_WITH_RULES),
            (HAND_PATH, stock_way(HAND)),
            (b".temper/charters/implementer.md", &build),
            (b".temper/charters/reviewer.md", &review),
        ],
    );
    let nested = words_documents_way(MILESTONE)
        .replace("gathers = \"goal\"\n", concat!(
            "gathers = \"goal\"\nholds = [\"branch\"]\ninto = \"base\"\ngates = []\ncatch_up = \"after-each-landing\"\n",
            "landing = { ci = false, up_to_date = true, approvals = [{ role = \"owner\", people = 1 }] }\n",
        ))
        .replace("executor = { agent = \"goal\" }\ncontract = \"report\"", "executor = { agent = \"reviewer\" }")
        .replace("lands = \"whole\"\ninto = \"base\"\ngates = []", "into = \"parent\"\ngates = [\"review\"]")
        .replace("delegates = { change = {} }", "delegates = { change = { at_most = 2 } }")
        .replace("landing = { ci = false, up_to_date = false }", "gates = []\nlanding = { ci = false, up_to_date = true }")
        .replace("agent = \"implementer\"", "agent = \"reviewer\"")
        .replace("[reaches]", "[tasks.review]\nexecutor = { agent = \"reviewer\" }\ncontract = \"verdict\"\n\n[reaches]");
    let answer = preview(&mut world, &[MILESTONE], None, &[(MILESTONE_PATH, nested.as_bytes())]).unwrap();
    let [row] = answer.ways.as_ref() else { panic!("one offered way") };
    assert!(row.path.is_none(), "a refused way has no path");
    assert_eq!(row.faults.as_ref(), [Box::from(
        b".temper/ways/milestone.toml: `goal`'s path into its parent's branch takes 33 stops; a nested path holds at most 32".as_slice(),
    )]);
    world.close();
}

#[test]
fn files_outside_the_batch_directories_fault_the_batch() {
    const OUTSIDE: &[u8] = b".temper/ways/extra/hotfix.toml";
    let mut world = world();
    super::tiers::sign_in(&mut world);
    let file = hotfix();
    let answer = preview(&mut world, &[HOTFIX], None, &[(file.path, file.text), (OUTSIDE, file.text)]).unwrap();
    assert!(answer.faults.iter().any(
        |fault| fault.as_ref() == b".temper/ways/extra/hotfix.toml: a batch holds ways' and charters' files alone"
    ));
    world.close();
}

#[test]
fn a_way_with_an_omitted_fault_has_no_path() {
    const RETAINED: u32 = w::CEILINGS.ways_batch_answer_faults;
    let mut world = batch_home();
    let file = hotfix();
    let damaged = std::str::from_utf8(file.text).unwrap().replace("agent = \"implementer\"", "agent = \"not-kept\"");
    let missing: Vec<_> = (0..RETAINED).map(|i| format!("missing-{i}")).collect();
    let mut offer: Vec<_> = missing.iter().map(String::as_bytes).collect();
    offer.extend([HAND, HOTFIX]);
    let answer = preview(&mut world, &offer, None, &[(file.path, damaged.as_bytes())]).unwrap();
    let [.., hand, hotfix] = answer.ways.as_ref() else { panic!("retained and faulty ways") };
    assert!(hand.path.is_some());
    assert!(hotfix.path.is_none() && hotfix.faults.is_empty());
    assert_eq!(answer.faults.len(), usize::try_from(RETAINED).unwrap());
    assert_eq!(answer.past, 1);
    world.close();
}
