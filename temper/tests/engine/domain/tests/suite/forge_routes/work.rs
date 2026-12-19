//! A work's start and move take the home tree, the core's admission and the keyed answer together.
use super::*;
use engine::{Application, ApplicationAnswer, StartChat, WorkWaysState};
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

#[expect(dead_code, reason = "Keep the domain-world sharing fixture separate from the step tests")]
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

// These walls are in the simulated world's time, not the clock of the runner.
const CEILING: Wall = Wall::from_nanos(Duration::from_secs(120).as_nanos());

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

#[expect(dead_code, reason = "Keep the domain-world sharing fixture separate from the step tests")]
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
    // The stock and offered ways' refusals are the ways crate's `a_direct_start_takes_its_way_by_the_code_it_is_handed`
    // and the kit's pushed-branch refusals; only the two that need a world's rows stay.
    let mut unread = unadopted();
    unread.refuse_temper_reads(true);
    unread.adopt();
    let mut no_repository = unadopted();
    no_repository.sign_in();
    no_repository.work_answers = Some(Vec::new());
    let before = no_repository.root.deployment().tasks;
    let writes = no_repository.writes.len();
    let reply = start_source(&mut no_repository, 151, source_request(None, PERSON_BRANCH, None));
    assert_eq!(
        reply,
        WorkOutcome::Refused { words: b"project project-1 has no repository a change lands into".as_slice().into() }
    );
    assert_eq!(no_repository.root.deployment().tasks, before);
    assert_eq!(no_repository.writes.len(), writes);
    unread.work_answers = Some(Vec::new());
    let before = unread.root.deployment().tasks;
    assert_eq!(ways(&mut unread).state, WorkWaysState::Unread);
    assert_eq!(start_source(&mut unread, 151, source_request(None, PERSON_BRANCH, None)), WorkOutcome::Unread);
    assert_eq!(unread.root.deployment().tasks, before);
    unread.close();
    no_repository.close();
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
