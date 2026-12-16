//! Home's status agent through the root and its durable document (temper/docs/design/domain/forge/status-agent.md, 1).
use super::*;
use jig_domain_core::test_access;
use jig_domain_core::{engine::store as engine_store, reads};
use jig_domain_notes as notes;
use skein_lib::{List, Wall};
use temper_engine_domain_forge::change_way::way_gate_number;
use temper_engine_domain_forge_change::Delegate;
use temper_engine_domain_world::kinds;

const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const REPORT: &[u8] =
    b"- The widget fix has landed.\n- The review passed and the branch is ready.\n\nProgress:\nWidgets: 812";

#[path = "status/shared.rs"]
pub(crate) mod shared;

fn status_world(allowed: bool, funded: bool) -> World {
    status_world_with_spec(allowed, funded, None)
}
fn status_world_with_spec(allowed: bool, funded: bool, spec_bytes: Option<u32>) -> World {
    status_world_with_sessions(allowed, funded, spec_bytes, Duration::from_secs(7200))
}
fn status_world_with_sessions(allowed: bool, funded: bool, spec_bytes: Option<u32>, lifetime: Duration) -> World {
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    if let Some(bytes) = spec_bytes {
        limits.tasks.spec_bytes = bytes;
    }
    limits.people.sign_in_lifetime = lifetime;
    configured_status_world(allowed, funded, &limits)
}
fn status_world_with_limits(allowed: bool, funded: bool, mut limits: engine::Limits) -> World {
    // The same signed-in person returns for the next sitting.
    limits.people.sign_in_lifetime = Duration::from_secs(7200);
    configured_status_world(allowed, funded, &limits)
}
fn configured_status_world(allowed: bool, funded: bool, limits: &engine::Limits) -> World {
    let model = walking::models()[0].clone();
    let llm = jig_protocol_config::Llm {
        models: (Box::new([model.clone()]))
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

        endpoints: Box::new([]),
        providers: Box::new([]),
    };
    let mut defaults = temper_engine_service_stock::stock::with_models(llm.models.clone(), limits.tasks.result_bytes);
    // Scripted workers use the same small run bounds as the other forge stories.
    for charter in &mut defaults.charters {
        let number = charter.number;
        let name = charter.name.take();
        let tools = charter.policy.tools;
        *charter = walking::charter();
        charter.number = number;
        charter.name = name;
        if number == 9 {
            charter.policy.tools = tools;
        }
    }
    if !funded {
        // The chat reserves the looking owner's entire pool, not the period.
        defaults.policies.get_mut(&1).expect("stock project policy").policy.roles[0].period_spend = 400;
    }
    // The reference's policy may withhold this charter; the procedure still gets made.
    if !allowed {
        for authority in [
            &mut defaults.rules.ceiling,
            &mut defaults.policies.get_mut(&1).expect("stock project policy").policy.ceiling,
        ] {
            authority.delegation.kinds = authority
                .delegation
                .kinds
                .iter()
                .copied()
                .filter(|kind| *kind != authority::Executor::Charter(9))
                .collect();
        }
        for role in &mut defaults.policies.get_mut(&1).expect("stock project policy").policy.roles {
            role.authority.delegation.kinds = role
                .authority
                .delegation
                .kinds
                .iter()
                .copied()
                .filter(|kind| *kind != authority::Executor::Charter(9))
                .collect();
        }
    }
    let world = World::configured_stock_limits(&defaults, &model, limits);
    if funded { world } else { world.with_budgets_on() }
}
fn settle(world: &mut World) {
    world.oracle_settle();
    assert!(world.store.pending.is_empty());
}
fn look_request(world: &mut World, number: u8) {
    world.send(engine::Event::Party(engine::PartyInput::Application {
        reply_to: ReplyTo::new(Token::new(u64::from(number))),
        sign_in: world.signed_in.expect("owner session"),
        key: [number; 16],
        scope: people::ApplicationScope::Project(PROJECT),
        digest: [number; 32],
        carried: None,
        request: engine::Application::Looked { project: PROJECT, act: forge_top::LookAct::Look },
    }));
}
fn looked(world: &mut World, number: u8) {
    look_request(world, number);
    settle(world);
    let looks: Vec<_> = world
        .store
        .rows
        .values()
        .filter_map(|record| match record {
            Record::Forge { row } => {
                if let forge_top::Stored::Looked(row) = row.as_ref() {
                    Some(row)
                } else {
                    None
                }
            }
            Record::Core(_) => None,
        })
        .collect();
    assert!(!looks.is_empty(), "look saved; replies={:?}", world.web_replies);
}
fn facts(world: &World) -> &forge_top::ProjectFacts {
    match world.store.rows.get(&Key::Forge(forge_top::Key::ProjectFacts { project: PROJECT })) {
        Some(Record::Forge { row }) => match row.as_ref() {
            forge_top::Stored::ProjectFacts(row) => row,
            other => panic!("facts: {other:?}"),
        },
        other => panic!("durable project facts: {other:?}"),
    }
}
fn person_brief(world: &World, party: u64) -> &forge_top::PersonBrief {
    let Some(Record::Forge { row }) =
        world.store.rows.get(&Key::Forge(forge_top::Key::PersonBrief { party, project: PROJECT }))
    else {
        panic!("durable person's brief")
    };
    let forge_top::Stored::PersonBrief(row) = row.as_ref() else { panic!("person brief row") };
    row
}
fn own_brief(world: &World) -> &forge_top::PersonBrief {
    person_brief(world, 1)
}
fn next_sitting(world: &mut World, number: u8) {
    world.advance_to(world.env.now.saturating_add(forge_top::SITTING));

    looked(world, number);
}
fn ready(allowed: bool) -> World {
    ready_with(allowed, true)
}
fn ready_with(allowed: bool, funded: bool) -> World {
    let (mut world, requester) = opened_chat(allowed, funded);
    land_and_look(&mut world, &requester);
    world
}
fn opened_chat(allowed: bool, funded: bool) -> (World, engine::Assignment) {
    opened_chat_in(status_world(allowed, funded))
}
fn open_status_world(mut world: World) -> World {
    world.adopt_with_checks(false, Box::new([1]));
    enable_status_agent(&mut world, 169);
    host_status_world(&mut world);
    world
}
fn host_status_world(world: &mut World) {
    let mut hello_event = protocol::hello_slots(CHANNEL, 3, Box::new([]));
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) =
        &mut hello_event
    else {
        panic!("worker hello")
    };
    hello.bounds.message_bytes = world.env.limits.tasks.result_bytes.max(world.env.limits.tasks.message_bytes);
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    world.send(hello_event);
    looked(world, 170);
}
fn opened_chat_in(world: World) -> (World, engine::Assignment) {
    opened_requester(world, true)
}
fn opened_requester(world: World, track_goal: bool) -> (World, engine::Assignment) {
    open_requester(world, track_goal, true)
}
fn open_requester(world: World, track_goal: bool, agent_on: bool) -> (World, engine::Assignment) {
    use temper_engine_domain_world::forge_routes::{ChangeOwner, change_method, start_change_owner};
    let kind = if track_goal { ChangeOwner::Goal } else { ChangeOwner::Untracked };
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, kind, true, bound);
    if agent_on {
        enable_status_agent(&mut world, 169);
    }
    host_status_world(&mut world);
    let requester =
        start_change_owner(&mut world, 92, b"Make the widget fix", tasks::TemplateBudget::AsAllowed { cap: Some(400) });
    (world, requester)
}
fn enable_status_agent(world: &mut World, key: u8) {
    let revision = kinds::revision(&world.store.rows);
    world.send(kinds::change(
        world.signed_in.expect("owner session"),
        revision,
        key,
        Box::new([kinds::status_agent_on(PROJECT)]),
    ));
    settle(world);
    assert_eq!(kinds::revision(&world.store.rows), revision + 1, "owner's change: {:?}", world.web_replies);
    assert!(world.root.forge().status_agent(PROJECT));
}

#[test]
fn a_project_owner_enables_runs_for_the_next_sitting() {
    let (mut world, requester) = open_requester(status_world(true, true), true, false);
    land(&mut world, &requester);
    let tasks = world.store.header().tasks;
    next_sitting(&mut world, 171);
    assert_eq!(world.store.header().tasks, tasks, "the off project starts no status task");
    assert!(world.root.forge().person_brief(1, PROJECT).is_none());
    assert!(!world.root.forge().status_agent(PROJECT));

    super::restored_starts::assert_member_cannot_enable_status_agent(&mut world);
    enable_status_agent(&mut world, 169);
    assert_eq!(world.store.header().tasks, tasks, "enabling alone starts nothing");
    next_sitting(&mut world, 172);
    let running = own_brief(&world).running.as_ref().expect("the next sitting starts a run");
    assert!(running.task.is_some());
    assert_eq!(running.main, 1);
    assert_eq!(run(&world).charter, 9);
}

fn land_and_look(world: &mut World, requester: &engine::Assignment) -> u64 {
    let change = land(world, requester);
    next_sitting(world, 171);
    change
}
fn land(world: &mut World, requester: &engine::Assignment) -> u64 {
    assert!(world.assigned.iter().all(|run| run.charter != 9), "the first look never spends");
    land_numbered(world, requester, 93, 1)
}
fn land_numbered(world: &mut World, requester: &engine::Assignment, number: u64, landed: u64) -> u64 {
    let call = engine::ChangeCall::words(b"Small fix".as_slice().into(), None);
    let answer = world.scripted_call(requester, number, engine::Tool::Change { changes: Box::new([call]) });
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change admitted: {answer:?}") };
    land_started(world, made[0].task, number, landed)
}

fn land_started(world: &mut World, change: u64, number: u64, landed: u64) -> u64 {
    let producer = super::questions::next_producer(world, change);
    let branch = super::questions::row(world, change).branch.clone();
    let base = world.main_tip();
    let body = format!("widget fixed {number}");
    let head = world.worker_commit(base, b"file", body.as_bytes());
    world.run_push(&producer, &branch, head, 1);
    goal_landing::status(world, head, raw::Check::Passed);
    answer(
        world,
        &producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(b"Small fix".as_slice().into()),
            connector: 1,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"pushed".as_slice().into(),
        },
    );
    let mut approved = None;
    for _ in 0..200 {
        world.tick();
        if let Some((reviewer, Delegate::Gate { .. })) =
            world.store.change_hot(change).expect("durable change").delegate
            && approved != Some(reviewer)
            && let Some(run) = world.assigned.iter().find(|run| run.task == reviewer).cloned()
        {
            approved = Some(reviewer);
            answer(
                world,
                &run,
                tasks::TaskResult::Verdict {
                    raised: Box::new([]),
                    code: 1,
                    fields: Box::new([]),
                    words: b"approved".as_slice().into(),
                },
            );
        }
        if world.store.rows.contains_key(&Key::Forge(forge_top::Key::ProjectFacts { project: PROJECT }))
            && facts(world).landed == landed
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert_eq!(
        world
            .store
            .rows
            .get(&Key::Forge(forge_top::Key::ProjectFacts { project: PROJECT }))
            .map(|_| facts(world).landed),
        Some(landed),
        "change={:?}; replies={:?}",
        super::questions::row(world, change),
        world.call_errors
    );
    change
}
fn run(world: &World) -> engine::Assignment {
    world
        .assigned
        .iter()
        .rev()
        .find(|run| run.charter == 9)
        .unwrap_or_else(|| panic!("status agent assigned; facts={:?}", facts(world)))
        .clone()
}
fn answer(world: &mut World, run: &engine::Assignment, result: tasks::TaskResult) {
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 5, None, b"Finished the task"));
    settle(world);
    let mut event = world.protocol.answer(
        CHANNEL,
        run.task,
        run.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        panic!("worker answer")
    };
    answer.turns = 1;
    world.send(event);
}
fn finish(world: &mut World, run: &engine::Assignment) {
    let party = world
        .store
        .rows
        .values()
        .find_map(|record| match record {
            Record::Forge { row } => match row.as_ref() {
                forge_top::Stored::PersonBrief(row)
                    if row
                        .running
                        .as_ref()
                        .and_then(|running| running.task)
                        .is_some_and(|task| live_task(world, task).delegates.contains(&run.task)) =>
                {
                    Some(row.party)
                }
                _ => None,
            },
            Record::Core(_) => None,
        })
        .expect("run's person brief");
    answer(world, run, tasks::TaskResult::Report { raised: Box::new([]), words: REPORT.into() });
    for _ in 0..200 {
        world.tick();
        if person_brief(world, party).running.is_none() && world.store.pending.is_empty() {
            return;
        }
    }
    panic!("status report heard; facts={:?}; task={:?}", facts(world), live_task(world, run.task).phase);
}
fn assert_report(brief: &forge_top::Brief) {
    assert_eq!(
        brief.points.as_ref(),
        [
            b"The widget fix has landed.".as_slice().into(),
            b"The review passed and the branch is ready.".as_slice().into()
        ]
    );
    assert_eq!(
        brief.purposes.as_ref(),
        [forge_top::Purpose { name: b"Widgets".as_slice().into(), pieces: Box::new([812]) }]
    );
}
fn assert_brief(world: &mut World) {
    let brief = own_brief(world).brief.as_ref().expect("saved status brief");
    assert_report(brief);
    assert_eq!(brief.landed, 1);
    assert_eq!(own_brief(world).running, None);
    let expected = brief.clone();
    let document =
        world.oracle_document(world.signed_in.expect("owner session"), PROJECT, forge_top::status_subject(PROJECT));
    let Some(forge_top::Document::Status(status)) = document else { panic!("status document") };
    assert_eq!(status.brief, Some(expected));
}
#[test]
fn a_stock_project_with_its_owners_pool_open_writes_its_brief() {
    // The walking model takes K's 256-unit floor: a chat is 24K.
    const CHAT_SPEND: u64 = 24 * 256;
    const POOL_SPEND: u64 = 80 * CHAT_SPEND;
    let (mut world, requester) = opened_chat(true, true);
    let period = tasks::Funder::Period { project: PROJECT, period: 1 };
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ledger(ledger)))) =
        world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ledger(period))))
    else {
        panic!("open period's funding")
    };
    let numbers = ledger.numbers;
    land_and_look(&mut world, &requester);
    let agent = run(&world);
    let tasks::Party::Task(procedure) = live_task(&world, agent.task).requester else { panic!("status procedure") };
    assert_eq!(live_task(&world, procedure).funder, tasks::Funder::Pool { project: PROJECT, person: 1, period: 1 });
    assert_eq!(test_access::core(world.root.test_engine()).tasks.payer(agent.task), Some(tasks::Payer::Party(1)));
    finish(&mut world, &agent);
    assert_brief(&mut world);
    assert_eq!(numbers.reserved, POOL_SPEND, "the owner's open pool reserves eighty chats");
    assert_eq!(
        numbers.budget - numbers.reserved - numbers.spent - numbers.spent_below,
        CHAT_SPEND,
        "one chat remains outside the pool"
    );
    world.close();
}
#[test]
fn a_look_after_a_landing_runs_the_agent_and_saves_its_brief() {
    let (mut world, requester) = opened_chat(true, true);
    land_and_look(&mut world, &requester);
    let goal = requester.task; // The fixture requests its change from a tracked goal.
    let agent = run(&world);
    let parent = live_task(&world, agent.task).requester;
    let tasks::Party::Task(parent) = parent else { panic!("procedure parent") };
    assert_eq!(live_task(&world, parent).executor(), tasks::Executor::Procedure { connector: 1, code: 5 });
    let words = core::str::from_utf8(&live_task(&world, agent.task).spec.words).expect("status words are UTF-8");
    assert!(words.contains(&format!("\n- {goal}: Small fix\n")), "{words}");
    assert!(!words.contains("Make the widget fix"), "{words}");
    assert!(!words.contains("Milestones:"));
    assert!(!words.contains("Standing roles:"));
    assert!(words.len() <= usize::try_from(world.env.limits.tasks.spec_bytes).expect("spec bound fits usize"));
    finish(&mut world, &agent);
    assert_brief(&mut world);
    world.close();
}
#[test]
fn stock_change_delegates_after_first_start() {
    stock_change_delegates(false);
}

#[test]
fn stock_change_delegates_after_restart() {
    stock_change_delegates(true);
}

fn stock_change_delegates(restart: bool) {
    use temper_engine_domain_world::starting;
    const REVIEW_GATE_PARAMETER: u32 = 7;
    let mut world = status_world(true, true);
    // Use the stock world's live root for first start, without its pre-opened store.
    world.store = temper_engine_domain_world::store::Store::with_limits(&world.env.limits);
    world.events = [engine::Event::Restart { pending: world.store.pending_generation }].into();
    world.sign_in();
    // A fake key envelope provides the payer without replacing the newly opened root.
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(10)),
                sign_in: world.signed_in.expect("owner's session"),
                key: [10; 16],
            },
            people::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange {
                holder: people::AccountHolder::Deployment,
                change: people::AccountChange::AddKey { provider: 1, join: None, digest: [10; 32] },
            },
        )),
        carrying: Some(jig_domain_core::Carrying::Key(jig_domain_core::Carried {
            number: 1_u64 << 63,
            digest: [10; 32],
        })),
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    settle(&mut world);
    assert!(
        matches!(world.web_replies.last(), Some(people::Reply::Outcome(people::Outcome::AccountKeyKept { .. }))),
        "deployment payer admitted: {:?}",
        world.web_replies
    );

    // With CI on the repository, the deployment floor's gate 1 is an agent review.
    // An explicit deployment review does not share the stock way's capped named review.
    world.adopt();
    enable_status_agent(&mut world, 169);
    host_status_world(&mut world);
    if restart {
        restart_status_world(&mut world);
    }
    for (number, landed) in [(93_u8, 1), (94, 2)] {
        let before = world.assigned.len();
        let mut call = starting::call(Some(b"change"));
        call.words = b"Small fix".as_slice().into();
        call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: Some(400) });
        let task = starting::task(&mut world, number, call, b"change");
        land_started(&mut world, task, u64::from(number), landed);
        let [producer, floor_review, named_review] = &world.assigned[before..] else {
            panic!("producer and two reviewers for landing {landed}: {:?}", &world.assigned[before..]);
        };
        let producer = goal_landing::ended(&world, producer.task).expect("producer finished");
        assert!(matches!(producer.contract, tasks::Contract::Change { .. }));
        for (review, gate) in [(floor_review, 1), (named_review, way_gate_number(0))] {
            let reviewer = goal_landing::ended(&world, review.task).expect("reviewer finished");
            assert!(matches!(reviewer.contract, tasks::Contract::Verdict { .. }));
            assert_eq!(producer.requester, reviewer.requester, "each delegate serves the change");
            assert!(
                reviewer
                    .spec
                    .parameters
                    .contains(&tasks::Parameter::Number { name: REVIEW_GATE_PARAMETER, value: gate }),
                "reviewer T{} serves gate {gate}",
                review.task
            );
        }
        let tasks::Party::Task(change) = producer.requester else { panic!("change procedure") };
        let row = super::questions::row(&world, change);
        assert_eq!((row.producing_charter, row.review_charter), (2, 4));
    }
    super::goal_branch::observe_goal_branch(&mut world, b"main");
    world.close();
}

#[test]
fn a_whole_goal_counts_as_one_piece_of_work_and_only_its_main_landing_reaches_the_brief() {
    const CHILD_TITLE: &[u8] = b"Prepare the widget on the goal branch";
    let mut world = open_status_world(status_world(true, true));
    goal_landing::project_plan(&mut world);
    let mut request = goal_branch::stock_request();
    request.values.budget = Some(tasks::TemplateBudget::Amount(400));
    let goal = goal_branch::assign_goal(&mut world, 92, request);
    let branch = format!("temper/{}/g{}", goal.task, goal.task);
    let at = world.assigned.len();
    let admitted =
        change_tool::change_landing(&mut world, &goal, 101, None, CHILD_TITLE, Some(engine::ChangeLanding::Goal));
    let engine::CallAnswer::Delegated(made) = admitted else { panic!("goal child admitted: {admitted:?}") };
    let child = made[0].task;
    let producer = reviews::next_assignment(&mut world, at);
    goal_landing::push_goal_child(&mut world, &producer, branch.as_bytes(), b"goal.txt", b"");
    let tasks::Contract::Change { connector, .. } = live_task(&world, producer.task).contract else {
        panic!("producer's change contract")
    };
    answer(
        &mut world,
        &producer,
        tasks::TaskResult::Change {
            raised: Box::new([]),
            title: tasks::ChangeTitle::new(CHILD_TITLE.into()),
            connector,
            kind: 2,
            resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
            words: b"Pushed".as_slice().into(),
        },
    );
    goal_landing::await_landed(&mut world, child);
    assert_eq!((facts(&world).landed, facts(&world).main), (1, 0));

    let landing = super::goal_closer::start_landing(&mut world, &goal);
    let head = goal_branch::branch_tip(&mut world, branch.as_bytes());
    goal_landing::status(&mut world, head, raw::Check::Passed);
    goal_landing::await_landed(&mut world, landing);

    let document = world.oracle_document(world.signed_in.unwrap(), PROJECT, forge_top::status_subject(PROJECT));
    let Some(forge_top::Document::Status(status)) = document else { panic!("status document") };
    assert_eq!((status.landed, status.main), (2, 1));
    next_sitting(&mut world, 171);
    let words = status_words(&world);
    let row = goal_landing::row(&world, landing);
    let title = core::str::from_utf8(&row.title).unwrap();
    assert_ne!(title, "");
    assert_eq!(goal_landing::row(&world, child).title.as_ref(), CHILD_TITLE);
    assert!(words.contains(&format!("\n- {}: {title}\n", goal.task)), "{words}");
    assert!(!words.contains(core::str::from_utf8(CHILD_TITLE).unwrap()), "{words}");
    let agent = run(&world);
    finish(&mut world, &agent);
    assert_eq!(own_brief(&world).brief.as_ref().unwrap().main, 1);
    world.close();
}

fn roles_world() -> (World, engine::Assignment) {
    roles_world_with_spec(None)
}
fn roles_world_with_spec(spec_bytes: Option<u32>) -> (World, engine::Assignment) {
    roles_world_after_open(opened_chat_in(status_world_with_spec(true, true, spec_bytes)))
}
fn roles_world_after_open((mut world, requester): (World, engine::Assignment)) -> (World, engine::Assignment) {
    settle(&mut world);
    drain_api(&mut world);
    let mut header = world.store.header();
    // Keep the role numbers in the brief's example, without creating unused tasks.
    header.tasks = 40;
    world.store.seed(
        Box::new([Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header)))]),
        Box::new([]),
    );
    restart_status_world(&mut world);
    (world, requester)
}

fn drain_api(world: &mut World) {
    for _ in 0..200 {
        if world.pending.is_empty() && world.store.pending.is_empty() {
            return;
        }
        world.tick();
    }
    panic!("forge answers drained before restart");
}

pub(crate) fn restart_status_world(world: &mut World) {
    let agent_on = world.root.forge().status_agent(PROJECT);
    drain_api(world);
    world.restart_same();
    for event in &mut world.events {
        if let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = event
        {
            hello.bounds.message_bytes = world.env.limits.tasks.result_bytes.max(world.env.limits.tasks.message_bytes);
            hello.bounds.inbox = world.env.limits.tasks.run_inbox;
        }
    }
    // First drain restoration itself, then observe stable quiescence like other status actions.
    world.until(Until::Ready);
    settle(world);
    assert_eq!(world.root.forge().status_agent(PROJECT), agent_on);
}

fn standing_role(world: &mut World, key: u8) -> u64 {
    let assignment = start_standing_role(world, key);
    park_chat(world, &assignment);
    assignment.task
}

fn start_standing_role(world: &mut World, key: u8) -> engine::Assignment {
    let intent = world.chat(PROJECT, b"Watch the tests");
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("role defaults")
    };
    let role = &mut batch[0];
    role.executor = people::TaskExecutor::Agent { charter: 13 };
    role.label = 3;
    role.tracked = None;
    role.flags.conversation = false;
    role.flags.ended_by = people::EndedBy::Standing;
    // Sixteen funds the same eight-unit run after keeping half for delegates.
    role.budget = people::Budget::AsAllowed { cap: Some(16) };
    assigned_chat(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    )
}

fn person_question(world: &mut World, requester: &engine::Assignment, call: u64) -> u64 {
    let mut delegate = temper_engine_domain_world::fixtures::report_delegate(b"May I continue?", Box::new([]));
    delegate.executor = tasks::Executor::Person(tasks::PersonAddress::Person(1));
    delegate.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
    delegate.authority.tools = tasks::Tools(0);
    delegate.authority.budget.spend = 1;
    let engine::CallAnswer::Delegated(made) =
        world.scripted_call(requester, call, engine::Tool::Delegate { batch: Box::new([delegate]) })
    else {
        panic!("person question delegated")
    };
    made[0].task
}

fn answer_person_question(world: &mut World, task: u64, key: u8) {
    let revision = live_task(world, task).revisions.person;
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::AnswerPerson {
                    task,
                    revision,
                    result: people::PersonResult::Report { words: b"Go ahead.".as_slice().into() },
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(key))),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [key; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    settle(world);
    assert!(goal_landing::ended(world, task).is_some(), "person question answered");
}

fn seed_note(world: &mut World, name: u64, role: u64, description: &[u8], body: &[u8]) {
    let scope = notes::Scope::Goal { project: PROJECT, goal: role };
    let entry = notes::Entry {
        name,
        scope: scope.clone(),
        description: description.into(),
        body: body.into(),
        references: List::with_capacity(0),
        author: notes::Author::Task { task: role, attempt: 1 },
        revision: 1,
        changed: world.env.wall,
    };
    let line = notes::Line { scope, name, description: description.into(), revision: 1 };
    world.store.seed(
        Box::new([
            Record::Core(jig_domain_core::Record::Notes(notes::Record::Entry(entry))),
            Record::Core(jig_domain_core::Record::Notes(notes::Record::Line(line))),
        ]),
        Box::new([]),
    );
}

fn status_words(world: &World) -> &str {
    let agent = run(world);
    core::str::from_utf8(&live_task(world, agent.task).spec.words).expect("UTF-8 status words")
}

#[test]
fn live_goal_progress_is_read_by_the_agent_not_put_in_its_words() {
    let (mut world, requester) = opened_chat(true, true);
    land(&mut world, &requester);
    settle(&mut world);
    person_question(&mut world, &requester, 100);
    person_question(&mut world, &requester, 101);
    let mut goal = live_task(&world, requester.task).clone();
    assert_eq!(goal.delegates.len(), 2);
    goal.ended_delegates.done = 1;
    world.store.seed(Box::new([live_record(goal)]), Box::new([]));
    restart_status_world(&mut world);
    next_sitting(&mut world, 171);
    let words = status_words(&world);
    assert!(!words.contains("Make the widget fix"), "{words}");
    assert!(!words.contains("1 of 3 parts done"), "{words}");
    assert!(!words.contains("2 questions open to a person"), "{words}");
    let query = jig_domain_core::documents::TaskQuery {
        project: Some(PROJECT),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: Some(true),
        work_roots: false,
        order: jig_domain_core::documents::QueryOrder::Priority,
        parts: List::with_capacity(0),
    };
    let reads::Answer::Tasks(expected) = world.party_read(reads::Read::Tasks { query, live: None, ended: None }) else {
        panic!("the party's task query")
    };
    let row = expected.live.iter().find(|row| row.chip.number == requester.task).expect("the party sees the goal");
    assert_eq!((row.delegates_done, row.delegates_total), (1, 3));
    let agent = run(&world);
    let (error, text) = status_host_call(&mut world, &agent, 1, b"see", br#"{"address":"goals"}"#, false);
    assert!(!error, "{text}");
    assert!(
        text.contains("goals of ") && text.contains("Make the widget fix") && text.contains("1 of 3 parts done"),
        "{text}"
    );
    let input = format!(r#"{{"address":"task {}"}}"#, requester.task);
    let (error, text) = status_host_call(&mut world, &agent, 2, b"see", input.as_bytes(), false);
    assert!(!error && text.contains("2 questions open to a person"), "{text}");
    finish(&mut world, &agent);
    world.close();
}

fn status_host_call(
    world: &mut World,
    agent: &engine::Assignment,
    position: u32,
    tool: &[u8],
    input: &[u8],
    writes: bool,
) -> (bool, String) {
    let completion = live_task(world, agent.task).turn() + 1;
    let name: Box<[u8]> = [agent.attempt.to_be_bytes().as_slice(), &completion.to_be_bytes(), &position.to_be_bytes()]
        .concat()
        .into_boxed_slice();
    world.protocol.host_calls = true;
    world.send(protocol::up(
        CHANNEL,
        host::LinkUp::Call {
            contract: temper_engine_smith::wire::VERSION,
            run: Token::new(agent.task),
            attempt: Token::new(agent.attempt),
            call: name.clone(),
            tool: tool.into(),
            input: input.into(),
            writes,
            deadline: Duration::from_secs(10),
        },
        engine::Parts::none(),
    ));
    for _ in 0..200 {
        if let Some((returned, error, text)) = world.protocol.host_replies.pop() {
            assert_eq!(returned, name);
            world.protocol.host_calls = false;
            return (error, String::from_utf8(text.into_vec()).expect("see renders text"));
        }
        world.tick();
    }
    panic!("status tool did not answer");
}

#[test]
fn a_roles_status_counts_live_person_questions_not_its_unchanged_now() {
    const NOW: &[u8] = b"Waiting on my person's answers.";
    // Each landing is separate work, not another change of the same goal.
    let (mut world, requester) = roles_world_after_open(opened_requester(status_world(true, true), false));
    let role = start_standing_role(&mut world, 110);
    assert_eq!(role.task, 41);
    let first = person_question(&mut world, &role, 100);
    let second = person_question(&mut world, &role, 101);
    park_chat(&mut world, &role);
    seed_note(&mut world, 1, role.task, b"now", NOW);
    restart_status_world(&mut world);
    land_and_look(&mut world, &requester);
    let words = status_words(&world);
    assert!(
        words.ends_with("Standing roles:\nRole 41, 2 questions open to a person:\nWaiting on my person's answers.\n"),
        "{words}"
    );
    let agent = run(&world);
    finish(&mut world, &agent);
    answer_person_question(&mut world, first, 120);
    answer_person_question(&mut world, second, 121);
    let resumed = world.assigned.iter().rev().find(|run| run.task == role.task).expect("role heard answers").clone();
    park_chat(&mut world, &resumed);
    world.advance_to(world.env.now.saturating_add(Duration::from_secs(3601)));

    // The fake credential provider renews the forge grant across clock jumps.
    world.send(engine::Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
    land_numbered(&mut world, &requester, 94, 2);
    looked(&mut world, 172);
    let words = status_words(&world);
    assert!(words.ends_with("Standing roles:\nRole 41:\nWaiting on my person's answers.\n"), "{words}");
    let agent = run(&world);
    finish(&mut world, &agent);
    // Let the live branch watch hear the second landing before the restart oracle.
    super::goal_branch::observe_goal_branch(&mut world, b"main");
    world.close();
}

#[test]
fn the_status_words_carry_each_standing_roles_now_after_the_findings() {
    const NOW: &[u8] = b"Repairing the flaky test.\nWaiting for change 52.";
    let (mut world, requester) = roles_world();
    assert_eq!(standing_role(&mut world, 110), 41);
    assert_eq!(standing_role(&mut world, 111), 42);
    seed_note(&mut world, 1, 41, b"now extra", b"Not an exact description");
    seed_note(&mut world, 9, 41, b"now", b"Not the lowest-numbered Now");
    seed_note(&mut world, 4, 41, b"now", NOW);
    restart_status_world(&mut world);
    land_and_look(&mut world, &requester);
    let words = status_words(&world);
    assert!(words.ends_with(
        "Open findings: none\nStanding roles:\nRole 41:\nRepairing the flaky test.\nWaiting for change 52.\nRole 42:\nno Now yet\n"
    ), "{words}");
    let agent = run(&world);
    finish(&mut world, &agent);
    world.close();
}

#[test]
fn status_nows_stop_at_a_character_edge_and_at_the_eight_lowest_roles() {
    let (mut world, requester) = roles_world();
    for key in 110..120 {
        standing_role(&mut world, key);
    }
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Cancel {
                    task: 43,
                    reason: b"No longer needed".as_slice().into(),
                    grace: None,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(240)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [240; 16],
                },
                scope: intent.scope,
                ops: intent.ops,
                compound: intent.compound,
            }
        }),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    settle(&mut world);
    assert!(goal_landing::ended(&world, 43).is_some(), "role cancelled before the look");
    world.assigned.retain(|run| run.task != 43);
    let body = "界".repeat(400); // 1,200 bytes; byte 1,024 is inside a character.
    seed_note(&mut world, 1, 41, b"now", body.as_bytes());
    restart_status_world(&mut world);
    land_and_look(&mut world, &requester);
    let words = status_words(&world);
    let roles = words.split_once("Standing roles:\n").expect("roles part").1;
    let (first, rest) = roles
        .strip_prefix("Role 41:\n")
        .expect("lowest role first")
        .split_once("\nRole 42:\n")
        .expect("next role after Now");
    assert_eq!(first, "界".repeat(341)); // 1,023 complete UTF-8 bytes.
    assert!(rest.starts_with("no Now yet\nRole 44:\n"));
    let numbers: Vec<_> = roles.lines().filter(|line| line.starts_with("Role ")).collect();
    assert_eq!(
        numbers,
        ["Role 41:", "Role 42:", "Role 44:", "Role 45:", "Role 46:", "Role 47:", "Role 48:", "Role 49:"]
    );
    let agent = run(&world);
    finish(&mut world, &agent);
    world.close();
}

#[test]
fn a_failed_now_read_omits_only_its_role_and_still_starts_status() {
    let (mut world, requester) = roles_world();
    standing_role(&mut world, 110);
    standing_role(&mut world, 111);
    seed_note(&mut world, 1, 41, b"now", b"This read fails");
    seed_note(&mut world, 2, 42, b"now", b"Still working");
    restart_status_world(&mut world);
    land(&mut world, &requester);
    world.advance_to(world.env.now.saturating_add(forge_top::SITTING));

    world.defer_note_answers = true;
    look_request(&mut world, 171);
    let mut failed = false;
    for _ in 0..200 {
        for event in &mut world.events {
            if let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { result, .. })) = event
                && let engine_store::Answer::Rows(engine_store::Rows::Records { records, .. }) = result
                && records.iter().any(|record| {
                    matches!(record,
                        jig_domain_core::Record::Notes(notes::Record::Entry(entry)) if entry.name == 1)
                })
            {
                *result = engine_store::Answer::Failed(engine_store::Failure::Failed);
                failed = true;
            }
        }
        world.tick();
        if world.assigned.iter().any(|run| run.charter == 9) {
            break;
        }
    }
    assert!(failed, "the role's entry load was failed");
    settle(&mut world);
    let words = status_words(&world);
    assert!(!words.contains("Role 41:"), "{words}");
    assert!(words.ends_with("Standing roles:\nRole 42:\nStill working\n"), "{words}");
    let agent = run(&world);
    finish(&mut world, &agent);
    world.close();
}

#[test]
fn status_words_trim_roles_from_the_end() {
    const BOUND: u32 = 1024;
    let (mut world, requester) = roles_world_with_spec(Some(BOUND));
    standing_role(&mut world, 110);
    standing_role(&mut world, 111);
    seed_note(&mut world, 1, 41, b"now", &vec![b'a'; 1024]);
    seed_note(&mut world, 2, 42, b"now", &vec![b'b'; 1024]);
    restart_status_world(&mut world);
    land(&mut world, &requester);
    let goal = requester.task;
    next_sitting(&mut world, 171);
    let words = status_words(&world);
    assert_eq!(words.len(), usize::try_from(BOUND).expect("spec bound"));
    assert!(words.contains(&format!("\n- {goal}: Small fix\n")), "{words}");
    assert!(words.contains("Open findings: none\nStanding roles:\nRole 41:\n"), "{words}");
    assert!(!words.contains("Role 42:"));
    assert!(words.ends_with("aaa..."));
    let agent = run(&world);
    finish(&mut world, &agent);
    world.close();
}

#[test]
fn its_words_name_the_people_who_signed() {
    for has_signers in [false, true] {
        let (mut world, requester) = opened_chat(true, true);
        land(&mut world, &requester);
        let goal = requester.task;
        let mut saves = Vec::new();
        for (person, login, name) in [
            (4, b"sam".as_slice(), b"Sam".as_slice()),
            (7, b"seven".as_slice(), b"".as_slice()),
            (9, b"former".as_slice(), b"Former member".as_slice()),
        ] {
            saves.push(Record::Core(jig_domain_core::Record::People(people::Stored::Person {
                number: person,
                identity: people::Identity {
                    key: forge_top::user_key(1, person + 100),
                    login: login.into(),
                    name: name.into(),
                },
            })));
        }
        for record in world.store.rows.values() {
            let mut record = record.clone();
            match &mut record {
                Record::Core(jig_domain_core::Record::People(people::Stored::Roles { project: PROJECT, holdings })) => {
                    let mut members = holdings.to_vec();
                    for person in [4, 7] {
                        members.push(people::Holding { person, role: people::Role::Member });
                    }
                    *holdings = members.into_boxed_slice();
                    saves.push(record);
                }
                Record::Forge { row } => {
                    if let forge_top::Stored::LandingLog(log) = row.as_mut() {
                        for landing in &mut log.landings {
                            for change in &mut landing.changes {
                                if has_signers {
                                    change.signed = [4, 7, 9]
                                        .into_iter()
                                        .map(|person| forge_top::SignOff {
                                            person,
                                            head: landing.commit,
                                            at: landing.at,
                                        })
                                        .collect();
                                }
                            }
                        }
                        saves.push(record);
                    }
                }
                Record::Core(_) => {}
            }
        }
        world.drain_cut();
        let mut header = world.store.header();
        header.people = header.people.max(9);
        saves.push(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))));
        world.store.seed(saves.into_boxed_slice(), Box::new([]));
        world.restart_same();
        for event in &mut world.events {
            if let engine::Event::Worker(engine::WorkerInput::Link {
                link: engine::Link::Hello { hello, .. }, ..
            }) = event
            {
                hello.bounds.message_bytes =
                    world.env.limits.tasks.result_bytes.max(world.env.limits.tasks.message_bytes);
                hello.bounds.inbox = world.env.limits.tasks.run_inbox;
            }
        }
        settle(&mut world);
        next_sitting(&mut world, 171);
        let agent = run(&world);
        let words = core::str::from_utf8(&live_task(&world, agent.task).spec.words).expect("status words are UTF-8");
        if has_signers {
            assert!(
                words.contains(&format!("\n- {goal}: Small fix (signed by person 4, person 7 and person 9)\n")),
                "{words}"
            );
            assert!(
                words.ends_with(
                    "People who signed:\n- person 4: Sam\n- person 7: seven\n- person 9: no longer a member\nOpen findings: none\n"
                ),
                "{words}"
            );
        } else {
            assert!(!words.contains("People who signed:"), "{words}");
        }
        finish(&mut world, &agent);
        world.close();
    }
}

#[test]
fn status_findings_follow_signers_precede_roles_and_trim_from_the_end() {
    let mut complete = String::new();
    for bound in [None, Some(1024)] {
        let (mut world, requester) = roles_world_with_spec(bound);
        let role = standing_role(&mut world, 110);
        land(&mut world, &requester);
        drain_api(&mut world);
        seed_note(&mut world, 1, role, b"now", &vec![b'z'; 1024]);
        let mut saves = Vec::new();
        for record in world.store.rows.values() {
            if let Record::Forge { row } = record
                && let forge_top::Stored::LandingLog(log) = row.as_ref()
            {
                let mut log = log.clone();
                for landing in &mut log.landings {
                    for change in &mut landing.changes {
                        change.signed =
                            Box::new([forge_top::SignOff { person: 4, head: landing.commit, at: landing.at }]);
                    }
                }
                saves.push(Record::Forge { row: Box::new(forge_top::Stored::LandingLog(log)) });
            }
        }
        for (number, title) in [(1, b'a'), (2, b'b'), (3, b'c')] {
            saves.push(Record::Forge {
                row: Box::new(forge_top::Stored::Finding(forge_top::Finding {
                    filed_tests: None,
                    proof: None,
                    claims: 0,
                    claim: None,
                    rate: None,
                    trials: None,
                    ask: None,
                    proved: None,
                    escalation: None,
                    holding: None,
                    project: PROJECT,
                    number,
                    kind: forge_top::FindingKind::Qa,
                    severity: forge_top::Severity::High,
                    area: None,
                    state: forge_top::FindingState::New,
                    title: vec![title; 200].into_boxed_slice(),
                    body: Box::new([]),
                    filer: forge_top::Filer::Party(1),
                    at: world.env.wall,
                    why: None,
                    hander: None,
                    goal: None,
                    reason: None,
                    signature: None,
                    seen: None,
                    blame: None,
                    repair: None,
                    cleared: None,
                })),
            });
        }
        world.store.seed(saves.into_boxed_slice(), Box::new([]));
        restart_status_world(&mut world);
        next_sitting(&mut world, 171);
        let words = status_words(&world);
        assert!(words.contains("People who signed:\n- person 4: no longer a member\nOpen findings: 3\n- qa: 3 high\nHigh ones, newest first:\n"), "{words}");
        match bound {
            None => {
                assert!(
                    words.contains(&format!(
                        "- {} (qa)\n- {} (qa)\n- {} (qa)\nStanding roles:\nRole {role}:\n",
                        "c".repeat(200),
                        "b".repeat(200),
                        "a".repeat(200)
                    )),
                    "{words}"
                );
                complete = words.to_owned();
            }
            Some(bound) => {
                let bound = usize::try_from(bound).unwrap();
                assert_eq!(words.len(), bound);
                assert_eq!(words, format!("{}...", &complete[..bound - 3]));
                if bound == 1024 {
                    assert!(words.contains("Standing roles:\nRole 41:\n"), "only roles are cut: {words}");
                    assert!(words.ends_with("zzz..."));
                } else {
                    assert!(!words.contains("Standing roles:"), "findings are cut after all roles: {words}");
                    assert!(words.ends_with("bbb..."), "the findings' end is cut: {words}");
                }
            }
        }
        let agent = run(&world);
        finish(&mut world, &agent);
        world.close();
    }
}

fn milestone_record(world: &World, task: u64, name: &[u8]) -> tasks::TaskRecord {
    let mut row = live_task(world, task).clone();
    row.part = tasks::ExecutorPart::new(tasks::Executor::Procedure {
        connector: jig_domain_core::RECURRING,
        code: jig_domain_core::GATHERING,
    });
    row.label = 8;
    row.tracked = Some(0);
    row.flags.ended_by = tasks::EndedBy::Requester;
    row.spec.words = name.into();
    row
}

fn live_record(row: tasks::TaskRecord) -> Record {
    Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(Box::new(row))))
}

fn minute(hour: u64, minute: u64) -> Wall {
    // 2026-11-16, UTC, with seconds to show the words discard them.
    Wall::from_nanos((1_794_787_200 + hour * 3600 + minute * 60 + 17) * 1_000_000_000)
}

fn ended_milestone(task: u64, name: &[u8], at: Wall, outcome: forge_top::MilestoneOutcome) -> forge_top::MilestoneRow {
    forge_top::MilestoneRow {
        project: PROJECT,
        task,
        name: name.into(),
        last_landing: None,
        ended: Some(forge_top::MilestoneEnd { at, outcome, done: 5, failed: 0, closed: 1, spent: 0 }),
    }
}

fn milestone_row(row: forge_top::MilestoneRow) -> Record {
    Record::Forge { row: Box::new(forge_top::Stored::Milestone(row)) }
}

fn live_milestone_records(
    world: &World,
    goal: u64,
    store: u64,
    moves: u64,
    delegate: u64,
    moving: u64,
    catch_up: u64,
) -> Vec<Record> {
    let mut goal = live_task(world, goal).clone();
    goal.spec.words = b"S7 history in task logs".as_slice().into();
    goal.requester = tasks::Party::Task(store);
    goal.root = store;
    goal.depth = 1;
    goal.ended_delegates.done = 2;
    goal.delegates = Box::new([delegate]);
    let mut child = live_task(world, delegate).clone();
    child.requester = tasks::Party::Task(goal.number);
    child.root = store;
    child.depth = 2;
    child.label = 0;
    child.flags = tasks::Flags::PLAIN;
    let mut store = milestone_record(world, store, b"Store shape");
    store.procedure_mut().expect("procedure task fixture").concluded =
        Some(tasks::Concluded { by: 1, at: minute(21, 37) });
    store.ended_delegates.done = 7;
    store.delegates = Box::new([goal.number]);
    store.last_activity = minute(21, 38);
    let mut moves = milestone_record(world, moves, b"Moves");
    moves.ended_delegates = tasks::Endings { done: 2, failed: 1, cancelled: 0 };
    moves.delegates = Box::new([moving, catch_up]);
    moves.last_activity = minute(21, 36);
    let mut moving = live_task(world, moving).clone();
    moving.requester = tasks::Party::Task(moves.number);
    moving.root = moves.number;
    moving.depth = 1;
    moving.label = 0;
    moving.flags = tasks::Flags::PLAIN;
    // A live delegate from the root shares the milestone's tree, not its count.
    let mut update = live_task(world, catch_up).clone();
    update.spec.words = b"Catch up the milestone".as_slice().into();
    update.requester = tasks::Party::Task(moves.number);
    update.application_delegate = true;
    update.root = moves.number;
    update.depth = 1;
    update.label = 0;
    update.flags = tasks::Flags::PLAIN;
    vec![
        live_record(store),
        live_record(moves),
        live_record(goal),
        live_record(child),
        live_record(moving),
        live_record(update),
    ]
}

fn owed_red(number: u32, milestone: u64) -> Record {
    Record::Forge {
        row: Box::new(forge_top::Stored::Finding(forge_top::Finding {
            filed_tests: None,
            proof: None,
            claims: 0,
            claim: None,
            rate: None,
            trials: None,
            ask: None,
            proved: None,
            escalation: None,
            holding: None,
            project: PROJECT,
            number,
            kind: forge_top::FindingKind::Red,
            severity: forge_top::Severity::High,
            state: forge_top::FindingState::Dropped,
            title: b"Red after landing".as_slice().into(),
            body: Box::new([]),
            filer: forge_top::Filer::Party(1),
            at: minute(21, 41),
            area: None,
            why: None,
            hander: None,
            goal: None,
            reason: Some(b"Not pursuing".as_slice().into()),
            signature: None,
            seen: None,
            repair: None,
            blame: Some(forge_top::FindingBlame {
                moved: None,
                strength: forge_top::BlameStrength::Owned,
                landings: Box::new([forge_top::BlamedLanding {
                    members: Box::new([]),
                    commit: [1; 32],
                    goals: Box::new([forge_top::BlamedGoal { goal: 198, milestone: Some(milestone), person: None }]),
                }]),
            }),
            cleared: None,
        })),
    }
}

#[test]
fn status_words_keep_recently_ended_but_not_live_milestones() {
    let (mut world, requester) = roles_world();
    let store = standing_role(&mut world, 110);
    let moves = standing_role(&mut world, 111);
    let delegate = standing_role(&mut world, 112);
    let moving = standing_role(&mut world, 113);
    let role = standing_role(&mut world, 114);
    let catch_up = standing_role(&mut world, 115);
    land(&mut world, &requester);
    settle(&mut world);
    drain_api(&mut world);
    let mut saves = live_milestone_records(&world, requester.task, store, moves, delegate, moving, catch_up);
    let mut search = ended_milestone(200, b"Search", minute(21, 40), forge_top::MilestoneOutcome::Complete);
    search.last_landing = Some(forge_top::MilestoneLanding { at: minute(21, 40), goal: 198, change: 199 });
    let old = ended_milestone(201, b"Old", minute(19, 59), forge_top::MilestoneOutcome::Complete);
    let mut facts = forge_top::PersonBrief { party: 1, project: PROJECT, brief: None, running: None, unpaid: None };
    facts.brief = Some(forge_top::Brief {
        points: Box::new([b"Earlier brief".as_slice().into()]),
        tones: Box::new([forge_top::PointTone::None]),
        purposes: Box::default(),
        at: minute(20, 0),
        landed: 0,
        main: 0,
        findings: None,
    });
    saves.extend([
        milestone_row(forge_top::MilestoneRow {
            project: PROJECT,
            task: store,
            name: b"Store shape".as_slice().into(),
            last_landing: Some(forge_top::MilestoneLanding { at: minute(21, 38), goal: 10, change: 11 }),
            ended: None,
        }),
        milestone_row(search),
        milestone_row(old),
        owed_red(1, 200),
        owed_red(2, 200),
        owed_red(3, store),
        Record::Forge { row: Box::new(forge_top::Stored::PersonBrief(facts)) },
    ]);
    for record in world.store.rows.values() {
        if let Record::Forge { row } = record
            && let forge_top::Stored::LandingLog(log) = row.as_ref()
        {
            let mut log = log.clone();
            for landing in &mut log.landings {
                for change in &mut landing.changes {
                    landing.at = minute(21, 39);
                    change.signed = Box::new([forge_top::SignOff { person: 4, head: landing.commit, at: landing.at }]);
                }
            }
            saves.push(Record::Forge { row: Box::new(forge_top::Stored::LandingLog(log)) });
        }
        // The session remains live on the examples' wall date.
        if let Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { number, person, .. })) = record {
            saves.push(Record::Core(jig_domain_core::Record::People(people::Stored::SignIn {
                number: *number,
                person: *person,
                expires: minute(23, 0),
            })));
        }
    }
    world.store.seed(saves.into_boxed_slice(), Box::new([]));
    restart_status_world(&mut world);
    let totals = super::milestone_branch::totals(&mut world, moves);
    assert_eq!((totals.done, totals.failed, totals.closed, totals.live), (2, 1, 0, 1));
    // The sitting is two hours after the previous brief.
    world.advance_to(world.env.now.saturating_add(forge_top::SITTING));
    world.env.wall = minute(22, 0);
    looked(&mut world, 171);
    let words = status_words(&world);
    assert!(words.contains("Milestones:\n- Search: complete at 2026-11-16T21:40Z; 5 of 5 goals done, 1 closed; last landing 2026-11-16T21:40Z; 2 reds owed\nPeople who signed:\n- person 4: no longer a member\nOpen findings: 3\n- red: 3 high\nHigh ones, newest first:\n"), "{words}");
    for live in ["Store shape", "S7 history in task logs", "Moves", "parts done"] {
        assert!(!words.contains(live), "{live}: {words}");
    }
    assert!(!words.contains("Old"), "{words}");
    assert!(words.ends_with(&format!("Role {role}:\nno Now yet\n")), "{words}");
    let agent = run(&world);
    finish(&mut world, &agent);
    world.close();
}

#[test]
fn status_milestones_keep_eight_ended_newest_first() {
    let mut complete = String::new();
    for bound in [None, Some(650)] {
        let (mut world, requester) = opened_chat_in(status_world_with_spec(true, true, bound));
        land(&mut world, &requester);
        settle(&mut world);
        let mut saves = Vec::new();
        for n in 0..9u8 {
            let mut row = ended_milestone(
                208 - u64::from(n),
                format!("Ended {n}").as_bytes(),
                minute(21, u64::from(n)),
                if n == 8 { forge_top::MilestoneOutcome::Ended } else { forge_top::MilestoneOutcome::Closed },
            );
            if n == 8 {
                row.ended.as_mut().unwrap().failed = 1;
            }
            saves.push(milestone_row(row));
        }
        world.store.seed(saves.into_boxed_slice(), Box::new([]));
        restart_status_world(&mut world);
        next_sitting(&mut world, 171);
        let words = status_words(&world);
        if let Some(bound) = bound {
            let bound = usize::try_from(bound).expect("spec bound");
            assert_eq!(words.len(), bound);
            assert_eq!(words, format!("{}...", &complete[..bound - 3]));
            assert!(words.contains("Milestones:\n- Ended 8:"), "{words}");
            assert!(!words.contains("Open findings:"), "the end is trimmed first: {words}");
        } else {
            complete = words.to_owned();
            let milestones =
                words.split_once("Milestones:\n").expect("milestone part").1.split_once("Open findings:").unwrap().0;
            let lines: Vec<_> = milestones.lines().collect();
            assert_eq!(lines.len(), 8, "{words}");
            assert_eq!(lines[0], "- Ended 8: ended at 2026-11-16T21:08Z; 5 of 6 goals done, 1 failed, 1 closed");
            for (line, n) in lines[1..].iter().zip((1..8).rev()) {
                assert_eq!(*line, format!("- Ended {n}: closed at 2026-11-16T21:0{n}Z; 5 of 5 goals done, 1 closed"));
            }
        }
        let agent = run(&world);
        finish(&mut world, &agent);
        world.close();
    }
}

#[test]
fn the_run_offers_only_see_and_keeps_no_grants_or_workspace() {
    let mut world = ready(true);
    let agent = run(&world);
    let task = live_task(&world, agent.task);
    assert_eq!(task.authority.tools, tasks::Tools(jig_domain_core::ToolFamilies::JIG.ask.0));
    assert!(task.authority.grants.is_empty());
    assert_eq!(task.authority.notes.0, 0);
    assert!(task.authority.note_resources.is_empty());
    assert!(task.authority.delegation.kinds.is_empty());
    assert_eq!(task.authority.delegation.tasks, 0);
    assert_eq!(task.authority.delegation.depth, 0);
    assert!(agent.workspace.repositories.is_empty());
    let charter = temper_engine_smith::charter(&agent);
    assert_eq!(charter.grants.host_tools.iter().map(|tool| tool.name.as_ref()).collect::<Vec<_>>(), [b"see"]);
    let (error, text) = status_host_call(&mut world, &agent, 1, b"see", br#"{"address":"settings"}"#, false);
    assert!(error && text.starts_with("see: no address settings"), "{text}");
    let (error, text) =
        status_host_call(&mut world, &agent, 2, b"remember", br#"{"action":"add","text":"not a read"}"#, true);
    assert!(error && text.contains("only the see tool"), "{text}");
    finish(&mut world, &agent);
    world.close();
}
#[test]
fn its_task_is_unlisted_and_asks_nobody() {
    let mut world = ready(true);
    let agent = run(&world);
    let child = live_task(&world, agent.task);
    assert_eq!(child.flags, tasks::Flags::PLAIN);
    assert_eq!(child.tracked, None);
    assert!(!child.spec.asks);
    assert_eq!(child.wake, tasks::WakePolicy::DEFAULT);
    let tasks::Party::Task(parent) = child.requester else { panic!("procedure parent") };
    assert!(!live_task(&world, parent).spec.asks);
    assert_eq!(live_task(&world, parent).flags, tasks::Flags::PLAIN);
    assert!(world.store.rows.values().all(|record| !matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) if matches!(row.executor(), tasks::Executor::Person(_)))));
    finish(&mut world, &agent);
    world.close();
}
#[test]
fn a_refused_run_lets_the_next_sitting_try() {
    let mut world = ready(false);
    assert!(own_brief(&world).running.is_none());
    assert!(own_brief(&world).brief.is_none());
    assert!(world.assigned.iter().all(|run| run.charter != 9));
    let before = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))
        if row.executor() == (tasks::Executor::Procedure { connector: 1, code: 5 }))
        })
        .count();
    assert_eq!(before, 1, "the refused procedure still terminates");
    next_sitting(&mut world, 172);
    let after = world
        .store
        .rows
        .values()
        .filter(|record| {
            matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))
        if row.executor() == (tasks::Executor::Procedure { connector: 1, code: 5 }))
        })
        .count();
    assert_eq!(after, 2);
    assert!(own_brief(&world).running.is_none());
    world.close();
}
#[test]
fn a_project_task_limit_refusal_lets_the_next_sitting_try() {
    admission_refusal_retries(true);
}

#[test]
fn a_live_task_limit_refusal_lets_the_next_sitting_try() {
    admission_refusal_retries(false);
}

#[expect(
    clippy::too_many_lines,
    reason = "the same story checks admission, effects and replay through the scoped acts"
)]
fn admission_refusal_retries(project_limit: bool) {
    const TASKS: u32 = 6;
    let mut limits = temper_engine_domain_world::forge_routes::box_limits();
    assert!(limits.tasks.tasks > TASKS);
    assert!(limits.tasks.project_tasks > TASKS);
    if project_limit {
        limits.tasks.project_tasks = TASKS;
    } else {
        limits.tasks.tasks = TASKS;
        limits.tasks.exemptions = limits.tasks.exemptions.min(TASKS);
        limits.people.operations = limits.people.operations.min(TASKS);
    }
    let (mut world, requester) = opened_chat_in(status_world_with_limits(true, true, limits));
    land(&mut world, &requester);
    settle(&mut world);
    let mut fillers = Vec::new();
    for key in 180..186 {
        let live = world
            .store
            .rows
            .values()
            .filter(|record| {
                matches!(record,
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
            if row.project == PROJECT)
            })
            .count();
        if live == usize::try_from(TASKS).expect("fixture task bound fits usize") {
            break;
        }
        let intent = world.chat(PROJECT, b"Keep a place until the next sitting");
        let project = intent.project();
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
            intent.ops.into_boxed().into_iter().next()
        else {
            panic!("filler task template")
        };
        let filler = &mut batch[0];
        filler.executor = people::TaskExecutor::Person(people::PersonAddress::Role(0));
        filler.contract = people::Contract::Report { words: jig_domain_tasks::REPORT_FLOOR };
        filler.flags.conversation = false;
        filler.budget = people::Budget::Named;
        filler.authority.spend = 32;
        filler.authority.delegation = people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(project),
                    jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(u64::from(key))),
                        sign_in: world.signed_in.expect("owner session"),
                        key: [key; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        settle(&mut world);
        let task = world.store.header().tasks;
        assert_eq!(live_task(&world, task).executor(), tasks::Executor::Person(tasks::PersonAddress::Role(0)));
        fillers.push(task);
    }
    assert!(fillers.len() >= 2, "two places can return to the status procedure and its delegate");
    assert_eq!(
        world
            .store
            .rows
            .values()
            .filter(|record| matches!(record, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_)))))
            .count(),
        usize::try_from(TASKS).expect("fixture task bound fits usize")
    );

    next_sitting(&mut world, 171);
    assert_eq!(own_brief(&world).running, None);
    assert_eq!(own_brief(&world).brief, None);
    assert!(world.assigned.iter().all(|run| run.charter != 9));
    assert!(world.store.rows.values().all(|record| !matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
        if row.executor() == (tasks::Executor::Procedure { connector: 1, code: 5 }))));

    // Return two places without changing either admission bound.
    for (at, task) in fillers.into_iter().take(2).enumerate() {
        let key = 190_u8 + u8::try_from(at).expect("two filler cancellations");
        world.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = jig_domain_people::PartyIntent::one(
                    jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                    jig_domain_contract::ops::Op::Cancel {
                        task,
                        reason: b"Make room for status".as_slice().into(),
                        grace: None,
                    },
                );
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(u64::from(key))),
                        sign_in: world.signed_in.expect("owner session"),
                        key: [key; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        settle(&mut world);
    }
    next_sitting(&mut world, 172);
    let agent = run(&world);
    assert_eq!(agent.charter, 9);
    finish(&mut world, &agent);
    assert_brief(&mut world);
    world.close();
}

#[test]
fn a_restart_mid_run_still_saves_the_brief() {
    let mut world = ready(true);
    let agent = run(&world);
    world.restart_same();
    for event in &mut world.events {
        if let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = event
        {
            hello.bounds.message_bytes = world.env.limits.tasks.result_bytes.max(world.env.limits.tasks.message_bytes);
            hello.bounds.inbox = world.env.limits.tasks.run_inbox;
        }
    }
    settle(&mut world);
    assert_eq!(world.assigned.iter().filter(|run| run.charter == 9).count(), 1, "restart delegates once");
    finish(&mut world, &agent);
    assert_brief(&mut world);
    world.close();
}

#[test]
fn no_unreserved_spend_refuses_the_run_without_a_task() {
    let mut world = ready_with(true, false);
    assert_eq!(own_brief(&world).running, None);
    assert_eq!(own_brief(&world).brief, None);
    assert!(own_brief(&world).unpaid.is_some());
    let pool = test_access::core(world.root.test_engine())
        .tasks
        .funding(tasks::Funder::Pool { project: PROJECT, person: 1, period: 1 })
        .expect("owner's open pool");
    assert_eq!(pool.numbers.budget, pool.numbers.reserved + pool.numbers.spent + pool.numbers.spent_below);
    assert!(world.store.rows.values().all(|record| !matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
        if matches!(row.executor(), tasks::Executor::Person(_)))));
    assert!(world.store.rows.values().all(|record| !matches!(record,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
        if row.executor() == (tasks::Executor::Procedure { connector: 1, code: 5 }))));
    world.close();
}
#[test]
fn failed_and_empty_reports_clear_the_run_and_save_nothing() {
    for result in [
        tasks::TaskResult::Failure { reason: b"cannot summarize".as_slice().into() },
        tasks::TaskResult::Report { raised: Box::new([]), words: b" \n\n ".as_slice().into() },
        tasks::TaskResult::Report { raised: Box::new([]), words: b"\n\nNo first paragraph".as_slice().into() },
        tasks::TaskResult::Report { raised: Box::new([]), words: b" \r\n\r\nNo first paragraph".as_slice().into() },
    ] {
        let mut world = ready(true);
        let agent = run(&world);
        answer(&mut world, &agent, result);
        for _ in 0..200 {
            world.tick();
            if own_brief(&world).running.is_none() && world.store.pending.is_empty() {
                break;
            }
        }
        assert_eq!(own_brief(&world).running, None);
        assert_eq!(own_brief(&world).brief, None);
        world.close();
    }
}
