//! A tracked goal's bounded issue is independent of its work and its close.
use jig_domain_host as host;
use jig_domain_link::EndpointBound;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_fake_forge_domain::api as raw;
use skein_lib::{Duration, Token};
use temper_engine_domain::{self as engine, Key, Record};
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::forge_routes::{World, box_limits};
use temper_engine_domain_world::protocol;

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const ASK_KEY: u8 = 92;
const FIRST_CALL: u64 = 100;
const STEPS: u32 = 200; // The root world's existing durable-round-trip allowance.
const CHILDREN: usize = 9;
const GOAL_BYTES: usize = 300;
const CHILD_BYTES: usize = 200;
const OP_BYTES: u32 = 512;
const PLAN_ITEMS: u32 = 8;
const BODY_BYTES: usize = 512;
const COMMENT_SLOTS: usize = 8;
const REPORT: &[u8] = b"The work is complete";
const CHILD_REPORT: &[u8] = b"Task complete";
const GOAL_BUDGET: u64 = 100_000;
const CHILD_BUDGET: u64 = 10;
const SPEND: u64 = 1_000_000; // Funding is incidental to this issue-bound story.
const MODEL_WINDOW: u32 = 1_048_576; // The init template's scripted stock model.
const MODEL_OUTPUT: u32 = 8192;
const PRICE_UNIT: u32 = 1_000_000;
const WORKER_SLOTS: u32 = 2; // The running goal and one report delegate.

const ISSUE_WAY: &[u8] = br"
headline = 'Project issues'
start = 'director'
[tasks.director]
executor = { agent = 'chat' }
delegates = { goal = {} }
[tasks.goal]
executor = { agent = 'chat' }
tracked = true
delegates = { report = {} }
[tasks.report]
executor = { agent = 'chat' }
";

fn model() -> engine::Model {
    engine::Model {
        provider: 1,
        dialect: 3,
        endpoint: 1,
        program: None,
        name: b"gpt-6-luna".as_slice().into(),
        cache_life_ms: 0,
        window: MODEL_WINDOW,
        output: MODEL_OUTPUT,
        input_price: 1,
        cached_price: 1,
        cache_write_price: None,
        output_price: 1,
        price_unit: PRICE_UNIT,
        efforts: Box::new([]),
        effort: None,
        speeds: Box::default(),
        speed: None,
    }
}

fn defaults() -> jig_domain_core::settings::Defaults {
    let llm = jig_protocol_config::Llm {
        endpoints: Box::new([]),
        providers: Box::new([]),
        models: (Box::new([model()]))
            .into_iter()
            .enumerate()
            .map(|(at, model)| jig_domain_core::settings::CatalogueModel {
                first_read: None,
                number: u32::try_from(at).expect("bounded fixture models") + 1,
                model,
                shown: None,
                description: None,
                picker: true,
                withdrawn: false,
                source: jig_domain_core::settings::ModelSource::Stock,
                estimated: false,
            })
            .collect(),
    };
    let mut defaults = temper_engine_service_stock::stock::with_models(llm.models.clone(), OP_BYTES);
    defaults.rules.period_spend = SPEND;
    defaults.rules.ceiling.budget.spend = SPEND;
    for charter in &mut defaults.charters {
        charter.spend = SPEND;
    }
    let policy = &mut defaults.policies.get_mut(&PROJECT).expect("stock policy").policy;
    policy.period_spend = SPEND;
    policy.ceiling.budget.spend = SPEND;
    for role in &mut policy.roles {
        role.period_spend = SPEND;
        role.authority.budget.spend = SPEND;
    }
    defaults
}

fn record(world: &World, task: u64) -> &tasks::TaskRecord {
    for key in [tasks::Key::Live(task), tasks::Key::Ended(task)] {
        if let Some(Record::Core(jig_domain_core::Record::Tasks(
            tasks::Stored::Live(row) | tasks::Stored::Ended(row),
        ))) = world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(key)))
        {
            return row;
        }
    }
    panic!("task {task} has no durable row");
}

fn issue(world: &World, task: u64) -> &forge::IssueRow {
    let Some(Record::Forge { row, .. }) = world.store.rows.get(&Key::Forge(forge::Key::Issue(task))) else {
        panic!("goal {task} has no durable issue row");
    };
    let forge::Stored::Issue(row) = row.as_ref() else {
        panic!("issue key");
    };
    row
}

fn advance(world: &mut World) {
    for _ in 0..STEPS {
        world.tick();
    }
}

fn assigned(world: &World, task: u64) -> engine::Assignment {
    world
        .assigned
        .iter()
        .rev()
        .find(|run| run.task == task)
        .unwrap_or_else(|| panic!("task {task} not assigned: {:?}", record(world, task)))
        .assignment
        .clone()
}

fn call(world: &mut World, run: &engine::Assignment, tool: engine::Tool) -> engine::CallAnswer {
    let before = world.answers.len();
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        FIRST_CALL + before as u64,
        engine::Call { completion: 1, position: u32::try_from(before + 1).expect("bounded calls"), tool },
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if world.answers.len() > before {
            return world.answers[before].clone();
        }
    }
    panic!("task {} call unanswered", run.task);
}

fn delegate(world: &mut World, run: &engine::Assignment, words: &[u8], tracked: bool) -> u64 {
    let mut authority = record(world, run.task).authority.clone();
    authority.delegation.tasks = if tracked { u32::try_from(CHILDREN).expect("bounded children") } else { 0 };
    authority.delegation.depth = u32::from(tracked);
    authority.budget.spend = if tracked { GOAL_BUDGET } else { CHILD_BUDGET };
    let recipes = jig_domain_core::test_access::core(world.root.test_engine()).work(run.task).expect("issue way");
    let recipe = recipes.named(if tracked { b"goal".as_slice() } else { b"report" }).expect("issue edge");
    let member = engine::Delegate {
        wake_mark: false,
        recipe: Some(recipe.name.clone()),
        recipes: None,
        charter: recipe.charter_ref(&recipes.name),
        charter_scope: tasks::CharterScope::Project,
        deadline: tasks::Deadline::Named,
        tracked: recipe.template.tracked,
        label: recipe.template.label,
        flags: recipe.template.flags,
        budget: people::Budget::Named,
        executor: tasks::Executor::Agent { charter: 17 },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: words.into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: recipe.template.contract.clone(),
        authority,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: recipe.template.wake,
    };
    let answer = call(world, run, engine::Tool::Delegate { batch: Box::new([member]) });
    let engine::CallAnswer::Delegated(made) = answer else {
        panic!("delegation: {answer:?}");
    };
    made[0].task
}

fn inbox_read(world: &World, run: &engine::Assignment) -> Option<u64> {
    run.messages
        .iter()
        .map(|word| word.number)
        .chain(world.delivered_messages.get(&(run.task, run.attempt)).into_iter().flatten().copied())
        .max()
}

fn consume_inbox(world: &mut World, run: &engine::Assignment) {
    let read = inbox_read(world, run);
    let turn = record(world, run.task).turn() + 1;
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, turn, 0, read, b"Read the delegates' reports"));
    advance(world);
}

fn answer(world: &mut World, run: &engine::Assignment, end: tasks::End) {
    let read = inbox_read(world, run);
    let turn = record(world, run.task).turn() + 1;
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, turn, 0, read, b"Read the inbox"));
    let mut event = world.protocol.answer(CHANNEL, run.task, run.attempt, 0, end, engine::Parts::none());
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        unreachable!("scripted worker answer");
    };
    answer.read = read.map(Token::new);
    answer.turns = turn;
    world.send(event);
    advance(world);
}

fn report(world: &mut World, run: &engine::Assignment, words: &[u8]) {
    answer(
        world,
        run,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
    );
}

fn world(failing: bool) -> (World, engine::Assignment, engine::Assignment) {
    configured_world(failing, &defaults())
}

fn configured_world(
    failing: bool,
    defaults: &jig_domain_core::settings::Defaults,
) -> (World, engine::Assignment, engine::Assignment) {
    let (mut world, chat) = configured_chat(failing, defaults, b"Complete the tracked work");
    let goal_task = delegate(&mut world, &chat, &[b'g'; GOAL_BYTES], true);
    answer(&mut world, &chat, tasks::End::Parked);
    let goal = assigned(&world, goal_task);
    (world, chat, goal)
}

fn configured_chat(
    failing: bool,
    defaults: &jig_domain_core::settings::Defaults,
    words: &[u8],
) -> (World, engine::Assignment) {
    let mut limits = box_limits();
    // Keep the projection story's operation and plan limits small enough to fill.
    limits.forge.client.op_bytes = OP_BYTES;
    limits.tasks.result_bytes = OP_BYTES;
    limits.forge.issue_policy.plan_items = PLAN_ITEMS;
    let mut world = World::configured_stock_limits(defaults, &model(), &limits);
    world.fake_env.limits.limits.files = world.fake_env.limits.limits.files.max(3);
    world.fake_env.limits.limits.content_bytes = world.fake_env.limits.limits.content_bytes.max(OP_BYTES);
    let mut world = temper_engine_domain_world::starting::method_world(
        world,
        &[
            (b".temper/ways.toml", b"offer = ['issues']\n"),
            (b".temper/ways/issues.toml", ISSUE_WAY),
            (b".temper/charters/chat.md", b"+++\nsettings = 'chat'\n+++\nReport work as requested.\n"),
        ],
    );
    world.fail_issue_writes = failing;
    let mut bounds = protocol::bounds();
    bounds.turns = 800;
    bounds.endpoints =
        Box::new([EndpointBound { endpoint: model().endpoint, window: MODEL_WINDOW, output: MODEL_OUTPUT }]);
    bounds.spend = defaults.rules.maximum_run_spend;
    bounds.time = Duration::from_secs(28_800);
    bounds.message_bytes = limits.tasks.message_bytes.max(limits.tasks.result_bytes);
    bounds.inbox = limits.tasks.run_inbox;
    world.send(engine::Event::Worker(engine::WorkerInput::Link {
        channel: CHANNEL,
        link: engine::Link::Hello {
            worker: 0,
            hello: jig_domain_link::Hello {
                fresh: false,
                application: Box::new([]),
                reads_usage: true,
                models: false,
                jobs: Box::default(),
                slots: WORKER_SLOTS,
                stop_bound: Duration::from_millis(100),
                workstreams: Box::new([]),
                hosting: Box::new([]),
                bounds,
            },
        },
    }));
    let mut work = temper_engine_domain_world::starting::call(Some(b"issues"));
    work.words = words.into();
    work.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
    let (task, _, _) = temper_engine_domain_world::starting::started(
        temper_engine_domain_world::starting::start(&mut world, ASK_KEY, work),
        b"issues",
    );
    advance(&mut world);
    let chat = assigned(&world, task);
    (world, chat)
}

fn assert_reported(world: &World, chat: u64, goal: u64) {
    let goal_row = record(world, goal);
    assert_eq!(goal_row.hold, 0, "goal was never held");
    assert!(
        matches!(&goal_row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. }))
        if words.as_ref() == REPORT),
        "goal closed: {:?}",
        goal_row.phase
    );
    assert!(
        record(world, chat).inbox.iter().any(|word| word.from == tasks::Party::Task(goal)
            && word.kind == tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) })
            && word.words.as_ref() == REPORT),
        "requester hears the goal's report"
    );
    assert!(
        !world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Projection(
            jig_domain_core::ProjectionKey::Goal(goal)
        ),))),
        "final projection settled"
    );
}

const REQUEST_TITLE: &[u8] = b"Add CSV export to widget.";
const REQUEST: &[u8] =
    b"Add CSV export to widget.\nBefore anything is changed, have the work tell me its plan and wait for my go-ahead.";

fn agreed_goal() -> (World, engine::Assignment) {
    let (mut world, chat) = configured_chat(false, &defaults(), REQUEST);
    assert_eq!(world.env.limits.forge.issue_policy.body_bytes, u32::try_from(BODY_BYTES).expect("stock body"));
    let mut start = engine::ChangeCall::words(REQUEST.into(), None);
    start.recipe = Some(b"goal".as_slice().into());
    let answer_start = call(
        &mut world,
        &chat,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall { wake_mark: false, call: start, advisor: None, agree: Some(true) }]),
        },
    );
    let engine::CallAnswer::Delegated(made) = answer_start else { panic!("start the agreed goal: {answer_start:?}") };
    let goal_task = made[0].task;
    answer(&mut world, &chat, tasks::End::Parked);
    let goal = assigned(&world, goal_task);
    (world, goal)
}

fn chip_title(world: &mut World, task: u64) -> Box<[u8]> {
    let jig_domain_core::reads::Answer::Document(document) =
        world.party_read(jig_domain_core::reads::Read::Task { task })
    else {
        panic!("task document");
    };
    let jig_domain_core::documents::Document::Task(task) = *document else {
        panic!("task document");
    };
    assert!(!task.chip.title.cut, "caller first line fits the chip");
    task.chip.title.bytes
}

#[test]
fn a_goal_and_its_issue_are_titled_by_the_callers_first_line() {
    let (mut world, goal) = agreed_goal();
    let number = issue(&world, goal.task).number.expect("issue created");
    let raw::Answer::Item { item, .. } = world
        .fake
        .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Item { number, after: 0, since: None })
        .expect("fake issue")
    else {
        panic!("item read");
    };
    assert_eq!(item.title.as_ref(), b"Add CSV export to widget");
    let body = item.body.strip_prefix(b"<!-- temper:key ").map_or(item.body.as_ref(), |marked| {
        let end = marked.iter().position(|byte| *byte == b'\n').expect("key line terminator");
        &marked[end + 1..]
    });
    assert!(body.starts_with(REQUEST_TITLE), "issue body opens with the request");
    assert!(item.title.len() + item.body.len() <= BODY_BYTES, "stock edit bound");
    assert_eq!(chip_title(&mut world, goal.task).as_ref(), REQUEST_TITLE);
}

#[test]
fn an_advisor_is_titled_by_the_callers_first_line() {
    const TITLE: &[u8] = b"Inspect widget CSV export.";
    let (mut world, goal) = agreed_goal();
    let engine::CallAnswer::Delegated(made) = call(
        &mut world,
        &goal,
        engine::Tool::Start {
            batch: Box::new([engine::StartCall {
                wake_mark: false,
                call: engine::ChangeCall::words(
                    b"Inspect widget CSV export.\nRead the code and report a plan; change nothing.".as_slice().into(),
                    None,
                ),
                advisor: Some(true),
                agree: None,
            }]),
        },
    ) else {
        panic!("advisor delegated");
    };
    assert_eq!(chip_title(&mut world, made[0].task).as_ref(), TITLE);
}

#[test]
fn a_goal_with_a_long_request_and_nine_tasks_reports_and_its_issue_fits() {
    const REPORTS_PER_READ: usize = 3; // Three results plus one reserved slot fit the box's eight messages.
    let (mut world, chat, goal) = world(false);
    for index in 0..CHILDREN {
        let child = delegate(&mut world, &goal, &[b't'; CHILD_BYTES], false);
        advance(&mut world);
        let child = assigned(&world, child);
        report(&mut world, &child, CHILD_REPORT);
        if (index + 1).is_multiple_of(REPORTS_PER_READ) {
            consume_inbox(&mut world, &goal);
        }
    }
    let number = issue(&world, goal.task).number.expect("issue created");
    report(&mut world, &goal, REPORT);
    assert_reported(&world, chat.task, goal.task);
    assert_eq!(record(&world, goal.task).made, u32::try_from(CHILDREN).expect("bounded children") + 1);
    let raw::Answer::Item { item, .. } = world
        .fake
        .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Item { number, after: 0, since: None })
        .expect("fake issue")
    else {
        panic!("item read");
    };
    let body = std::str::from_utf8(&item.body).expect("UTF-8 body");
    assert!(body.len() <= BODY_BYTES);
    assert!(
        item.title.len() + body.len() <= usize::try_from(OP_BYTES).expect("operation bound"),
        "edit fits client operation"
    );
    assert!(body.contains('…'));
    assert!(body.contains("2 more tasks"), "{body}");
    assert_eq!(item.state, raw::State::Closed);
    let raw::Answer::Comments(comments) = world
        .fake
        .inspect(&world.fake_env.limits, b"org/repo", &raw::Read::Comments { number, since: None })
        .expect("fake comments")
    else {
        panic!("comments read");
    };
    assert!(comments.len() <= COMMENT_SLOTS);
    assert!(
        comments
            .iter()
            .any(|comment| std::str::from_utf8(&comment.body).expect("comment").contains("more milestones; the last:"))
    );
    assert!(comments.last().expect("Finished").body.ends_with(b"Goal finished"));
}

#[test]
fn a_projection_that_keeps_failing_holds_neither_the_goal_nor_its_close() {
    let (mut world, chat, goal) = world(true);
    // Keep the same goal feed alive for multiple policy intervals.
    let interval = world.env.limits.forge.issue_policy.interval;
    let initial = world.env.wall;
    while world.env.wall.as_nanos() < initial.as_nanos() + interval.as_nanos() * 2 {
        world.tick();
    }
    report(&mut world, &goal, REPORT);
    assert_reported(&world, chat.task, goal.task);
    assert!(issue(&world, goal.task).failed);
    assert!(
        world
            .issue_write_times
            .windows(2)
            .any(|times| times[1].as_nanos() >= times[0].as_nanos() + interval.as_nanos()),
        "projection retried after interval"
    );
    assert!(world.issue_write_times.len() >= 2);
    restart_failed_history(world, goal.task, &defaults());
}

#[test]
fn a_refused_projection_holds_neither_the_goal_nor_its_close() {
    let mut defaults = defaults();
    defaults.policies.get_mut(&PROJECT).expect("stock policy").policy.projections = Box::new([]);
    let (mut world, chat, goal) = configured_world(false, &defaults);
    report(&mut world, &goal, REPORT);
    assert_reported(&world, chat.task, goal.task);
    assert!(issue(&world, goal.task).failed);
    assert!(world.issue_write_times.is_empty(), "policy refused before any backend write");
    restart_failed_history(world, goal.task, &defaults);
}

#[test]
fn a_pending_closing_projection_finishes_after_a_cold_restart() {
    let (mut world, chat, goal) = world(false);
    let number = issue(&world, goal.task).number.expect("issue opened before closing");
    let key = Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::Projection(
        jig_domain_core::ProjectionKey::Goal(goal.task),
    )));
    world.lose_issue_close = Some(number);
    report(&mut world, &goal, REPORT);
    for _ in 0..STEPS {
        let closing = matches!(world.store.rows.get(&key),
            Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Projection(
                jig_domain_core::ProjectionRecord::GoalHot { pending, .. }
            )))) if !pending.is_empty()
        );
        if closing && world.lost_issue_close.is_some() {
            break;
        }
        // Let resource releases and earlier feeds settle before taking the cut.
        world.tick();
    }
    advance(&mut world);
    assert!(world.lost_issue_close.is_some(), "real writer has an unanswered closing effect");
    assert!(issue(&world, goal.task).pending.is_some(), "closing writer remains pending");
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Projection(
        jig_domain_core::ProjectionRecord::GoalHot { goal: retained, pending, .. },
    )))) = world.store.rows.get(&key)
    else {
        panic!("durable closing projection")
    };
    assert!(matches!(retained.phase, tasks::Phase::Ended(_)));
    assert_eq!(pending.len(), 1, "forge closing settlement remains owed");
    let connector = pending[0];
    assert!(world.store.pending.is_empty(), "crash after the closing writes are durable");
    let entry = issue(&world, goal.task).pending.expect("uncertain closing write");
    let Some(Record::Forge { row }) = world.store.rows.get(&Key::Forge(forge::Key::Entry(entry))) else {
        panic!("durable closing entry")
    };
    let forge::Stored::Entry { entry, .. } = row.as_ref() else { panic!("closing entry row") };
    let write = entry.effect.write.clone();
    assert_eq!(world.lost_issue_close.as_ref(), Some(&write));
    assert!(
        matches!(write, skein_forge::api::Write::Close { number: item } if item == number),
        "closing write: {write:?}"
    );
    let expires = entry.attempt.expect("unanswered closing write was sent").expires;
    assert!(world.env.wall < expires, "the cut loses the answer before the attempt expires");
    world.store.crash(9762);
    let mut restarted = World::configured_stock_limits(&defaults(), &model(), &world.env.limits);
    restarted.store = world.store;
    restarted.fake = world.fake;
    restarted.fake_env = world.fake_env;
    let mut crossed_expiry = false;
    for _ in 0..STEPS {
        if !crossed_expiry && restarted.root.caught_up(connector) {
            // Test the outbox's saved attempt alarm, not the length of the fixture's ticks.
            let deadline = skein_lib::Time::from_nanos(expires.as_nanos());
            let before = skein_lib::Time::from_nanos(
                expires.as_nanos().checked_sub(restarted.tick_interval.as_nanos() + 1).expect("expiry past one tick"),
            );
            restarted.advance_to(before);
            restarted.tick();
            assert!(restarted.env.wall < expires && !restarted.writes.contains(&write), "no resend before expiry");
            restarted.advance_to(deadline);
            crossed_expiry = true;
        } else {
            restarted.tick();
        }
    }
    assert!(crossed_expiry, "the recovered forge reached its attempt alarm");
    assert_eq!(
        restarted.writes.iter().filter(|sent| **sent == write).count(),
        1,
        "one resend after expiry: {:?}",
        restarted.writes
    );
    assert!(restarted.root.ready());
    assert_reported(&restarted, chat.task, goal.task);
    assert!(!restarted.store.rows.contains_key(&Key::Forge(forge::Key::Issue(goal.task))));
    let raw::Answer::Item { item, .. } = restarted
        .fake
        .inspect(&restarted.fake_env.limits, b"org/repo", &raw::Read::Item { number, after: 0, since: None })
        .expect("recovered issue")
    else {
        panic!("item read")
    };
    assert_eq!(item.state, raw::State::Closed);
}

fn restart_failed_history(mut world: World, goal: u64, defaults: &jig_domain_core::settings::Defaults) {
    let historical = issue(&world, goal).clone();
    // Keep the old repository, but move today's home to a different adoption.
    let repository_key = Key::Forge(forge::Key::Repository(historical.repository));
    let Some(Record::Forge { row }) = world.store.rows.get(&repository_key) else { panic!("adopted repository") };
    let forge::Stored::Repository(mut previous) = row.as_ref().clone() else { panic!("repository row") };
    previous.home = false;
    let mut home = previous.clone();
    home.provider.repository = 4; // The forge world's other repository identity.
    home.name = b"lib".as_slice().into();
    home.home = true;
    world.store.seed(
        Box::new([
            Record::Forge { row: Box::new(forge::Stored::Repository(previous)) },
            Record::Forge { row: Box::new(forge::Stored::Repository(home)) },
        ]),
        Box::new([]),
    );
    world.store.crash(9761);
    let mut restarted = World::configured_stock_limits(defaults, &model(), &world.env.limits);
    restarted.store = world.store;
    restarted.fake = world.fake;
    restarted.fake_env = world.fake_env;
    advance(&mut restarted);
    assert!(restarted.root.ready(), "writer-produced failed Issue reaches ready after goal end and home change");
    assert_eq!(restarted.root.start_stop(), None);
    assert_eq!(issue(&restarted, goal), &historical, "failed projection remains diagnostic history");
    assert!(restarted.issue_write_times.is_empty(), "no failed projection retried");
}

fn ended_failed_goal() -> (World, u64, forge::IssueRow) {
    let (mut world, chat, goal) = world(true);
    let unfinished = issue(&world, goal.task).clone();
    report(&mut world, &goal, REPORT);
    assert_reported(&world, chat.task, goal.task);
    (world, goal.task, unfinished)
}

fn seed_failed_history(world: &mut World, row: forge::IssueRow) {
    // The ordinary closing feed replaces desired with a finished view. Inject the
    // retained R17 shapes after that real writer has failed and ended the goal.
    world.store.seed(Box::new([Record::Forge { row: Box::new(forge::Stored::Issue(row)) }]), Box::new([]));
}

#[test]
fn failed_unfinished_issue_history_restores_after_goal_end_and_home_change() {
    let (mut world, goal, unfinished) = ended_failed_goal();
    assert!(unfinished.desired.as_ref().expect("writer's active view").finished.is_none());
    let mut row = issue(&world, goal).clone();
    row.desired = unfinished.desired;
    seed_failed_history(&mut world, row);
    restart_failed_history(world, goal, &defaults());
}

#[test]
fn failed_issue_history_without_desired_restores_after_goal_end_and_home_change() {
    let (mut world, goal, _) = ended_failed_goal();
    let mut row = issue(&world, goal).clone();
    row.desired = None;
    seed_failed_history(&mut world, row);
    restart_failed_history(world, goal, &defaults());
}
