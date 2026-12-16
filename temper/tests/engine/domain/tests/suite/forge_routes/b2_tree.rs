//! Rung B2 under the box's stock funding and the init template's model.
use super::*;
use jig_domain_core::engine::store as engine_store;
use jig_domain_link::EndpointBound;

use jig_domain_core::{documents, reads};
use temper_engine_domain_world::forge_routes::box_limits;

const TOKENS_PER_TURN: u64 = 30_000;
const OUTPUT_PER_TURN: u64 = 1000;
const CHAT_TURNS: u64 = 2;
const WORK_TURNS: u64 = 3;
const ADVISOR_TURNS: u64 = 4;
const PRODUCER_TURNS: u64 = 6;
const REPAIR_TURNS: u64 = 4;
const REVIEW_TURNS: u64 = 3;
const STEPS: u32 = 200; // The root world's existing bound for a durable round trip.
const CHANNEL: Token = Token::new(7);
const PROJECT: u32 = 1;
const FORGE: u16 = 1;
const CHAT_KEY: u8 = 92;
const FIRST_CALL: u64 = 93; // Global fixture call names must be unique across actors.
const WORK_WORDS: &[u8] = b"Add CSV and JSON export to widget. First have an advisor read widget and report how the two exports should share the table's rows, without changing anything. Then tell me the plan and wait for my go-ahead. Make CSV first, and JSON only after CSV has landed, reusing what CSV adds.";
const ADVISOR_REPORT: &[u8] = b"Survey complete";
const PLAN: &[u8] = b"Survey complete: CSV first, then JSON reusing CSV's rows after it lands. Should I go ahead?";
const GO_AHEAD: &[u8] = b"Go ahead";
const ANSWER_KEY: u8 = 94; // The person's answer is a distinct durable request.
const WORK_REPORT: &[u8] = b"Both changes landed";
const CHAT_REPORT: &[u8] = b"Done: both landed";
const LOOKUP_JOINS: u32 = 1;

const B2_WAY: &[u8] = b"coordinate";
const B2_METHOD: &[(&[u8], &[u8])] = &[
    (b".temper/ways.toml", b"offer = ['coordinate']\n"),
    (b".temper/charters/owner.md", b"+++\nsettings = 'chat'\n+++\nCoordinate the person's work.\n"),
    (b".temper/charters/goal.md", b"+++\nsettings = 'goal'\n+++\nAsk the requester the plan and wait.\n"),
    (b".temper/charters/build.md", b"+++\nsettings = 'implementer'\n+++\nBuild the requested change.\n"),
    (
        b".temper/ways/coordinate.toml",
        br"headline = 'Coordinate exports'
start = 'owner'
[tasks.owner]
executor = { agent = 'owner' }
wakes = ['words', 'results', 'questions']
delegates = { goal = {}, change = {} }
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
wakes = ['results', 'questions']
delegates = { change = {} }
[tasks.change]
executor = 'change'
into = 'base'
producer = 'build'
[tasks.build]
executor = { agent = 'build' }
contract = 'change'
",
    ),
];

const CHAT_EXIT: &[u8] = b"accept-plan";
const CHAT_WAYS: &[u8] = b"offer = ['accept-plan']\n[chat]\nexecutor = { agent = 'chat' }\ncontract = 'report'\nholds = ['copy']\nconversation = true\n";
const CHAT_GOAL: &[u8] = br"headline = 'Work on the plan'
start = 'goal'
takes = ['words']
[tasks.goal]
executor = { agent = 'goal' }
tracked = true
";

#[derive(Clone, Copy)]
enum StartAs {
    Coordinator,
    Chat,
    Copy,
}

fn model() -> engine::Model {
    // Defaults, the root and worker bounds read the same init model within one story.
    static MODEL: std::sync::OnceLock<engine::Model> = std::sync::OnceLock::new();
    MODEL.get_or_init(super::stock::box_model).clone()
}

fn defaults() -> jig_domain_core::settings::Defaults {
    // This world scripts the worker; it never connects to an endpoint or real account.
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
    let mut defaults =
        temper_engine_service_stock::stock::with_models(llm.models.clone(), box_limits().tasks.result_bytes);
    // The question stories check resumption of the transcript, not the stock goal's fresh session policy.
    defaults.charters.iter_mut().find(|row| row.number == 5).expect("goal charter").policy.resume = true;
    defaults
}

fn world_with(defaults: &jig_domain_core::settings::Defaults) -> (World, engine::Assignment) {
    started_world(World::configured_stock_limits(defaults, &model(), &box_limits()), defaults)
}

fn started_world(world: World, defaults: &jig_domain_core::settings::Defaults) -> (World, engine::Assignment) {
    started_world_with_words(world, defaults, WORK_WORDS, StartAs::Coordinator)
}

fn started_world_with_words(
    mut world: World,
    defaults: &jig_domain_core::settings::Defaults,
    words: &[u8],
    mode: StartAs,
) -> (World, engine::Assignment) {
    use temper_engine_domain_world::starting;
    // Two slots let a caller delegate before it parks; no actor needs a third.
    const SLOTS: u32 = 2;
    if matches!(mode, StartAs::Chat) {
        world.adopt();
    } else {
        world.fake_env.limits.limits.files = 16;
        world.fake_env.limits.limits.content_bytes = 512;
        let mut files = B2_METHOD.to_vec();
        if matches!(mode, StartAs::Copy) {
            files[0].1 = CHAT_WAYS;
            files.push((b".temper/ways/accept-plan.toml", CHAT_GOAL));
            // An unlisted project chat has its person answer in their inbox.
            files.push((b".temper/charters/chat.md", super::work::CHARTER_WORDS));
        }
        world = starting::method_world(world, &files);
    }
    let mut bounds = protocol::bounds();
    bounds.turns = 800;
    bounds.endpoints =
        Box::new([EndpointBound { endpoint: model().endpoint, window: model().window, output: model().output }]);
    bounds.spend = defaults.rules.maximum_run_spend;
    bounds.time = Duration::from_secs(28_800);
    bounds.message_bytes = world.env.limits.tasks.message_bytes.max(world.env.limits.tasks.result_bytes);
    bounds.inbox = world.env.limits.tasks.run_inbox;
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
                slots: SLOTS,
                stop_bound: Duration::from_millis(100),
                workstreams: Box::new([]),
                hosting: Box::new([]),
                bounds,
            },
        },
    }));
    if matches!(mode, StartAs::Copy) {
        let call = engine::StartChat {
            project: PROJECT,
            words: words.into(),
            budget: None,
            deadline: None,
            llm: None,
            after: Box::new([]),
        };
        let (chat, _, _) = starting::started(starting::begin_chat(&mut world, CHAT_KEY, call), b"chat");
        world.until(Until::Assigned);
        let run = admitted(&world, chat);
        return (world, run);
    }
    if matches!(mode, StartAs::Coordinator) {
        let mut call = starting::call(Some(B2_WAY));
        call.words = words.into();
        call.values.budget = Some(defaults.templates[0].budget);
        let (task, _, _) = starting::started(starting::start(&mut world, CHAT_KEY, call), B2_WAY);
        world.until(Until::Assigned);
        let owner = admitted(&world, task);
        return (world, owner);
    }
    let chat = start_legacy_chat(&mut world, defaults, CHAT_KEY, words);
    (world, chat)
}

fn start_legacy_chat(
    world: &mut World,
    defaults: &jig_domain_core::settings::Defaults,
    key: u8,
    words: &[u8],
) -> engine::Assignment {
    // jig's Creating fixture supplies authority but hard-codes its own chat contract
    // and ending. Apply the stock template's fields instead of inheriting those.
    let intent = world.chat(PROJECT, words);
    let project = intent.project();
    let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
        intent.ops.into_boxed().into_iter().next()
    else {
        panic!("chat batch")
    };
    let template = &defaults.templates[0];
    let jig_domain_people::TemplateExecutor::Charter(charter) = template.executor else { panic!("stock charter") };
    let tasks::Contract::Report { words } = template.contract else { panic!("stock report") };
    let jig_domain_people::TemplateBudget::AsAllowed { cap } = template.budget else { panic!("stock budget") };
    batch[0].executor = people::TaskExecutor::Agent { charter };
    batch[0].contract = people::Contract::Report { words };
    batch[0].budget = people::Budget::AsAllowed { cap };
    batch[0].flags = people::Flags {
        ended_by: people::EndedBy::Requester,
        conversation: template.flags.conversation,
        listed: template.flags.listed,
        retention: people::Retention::Kept,
    };
    batch[0].label = template.label;
    batch[0].tracked = template.tracked;
    batch[0].llm = match template.llm {
        None => None,
        Some(_) => panic!("stock takes its charter model"),
    };
    assigned_chat(
        world,
        key,
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        ),
    )
}

fn stock_world() -> (World, engine::Assignment) {
    world_with(&defaults())
}

#[test]
fn a_goal_without_modify_cannot_modify_but_its_change_producer_can() {
    let mut configured = defaults();
    configured.charters.iter_mut().find(|row| row.number == 5).expect("goal charter").policy.modify = false;
    let (mut world, chat) = world_with(&configured);
    let task = goal(&mut world, &chat, false);
    super::park_chat(&mut world, &chat);
    advance(&mut world);
    let work = admitted(&world, task);
    assert_eq!(work.charter, 5);
    assert!(!work.run.policy.modify, "the configured charter withholds modification");
    assert!(matches!(work.run.contract, tasks::Contract::Report { .. }));
    let charter = temper_engine_smith::charter(&work);
    assert_eq!(charter.mode, smith_domain_run::Mode::Finite);
    assert!(charter.grants.tools.inspect);
    assert!(!charter.grants.tools.modify);
    assert!(charter.grants.deliver.is_none());

    agree_plan(&mut world, chat.task, &work);
    let work = admitted(&world, task);
    let change = delegated(
        &mut world,
        &work,
        engine::Tool::Change { changes: Box::new([engine::ChangeCall::words(b"Small fix".as_slice().into(), None)]) },
    );
    advance(&mut world);
    let producer = admitted(&world, next_child(&world, change, change));
    assert_eq!(producer.charter, 2);
    assert!(matches!(producer.run.contract, tasks::Contract::Change { .. }));
    let charter = temper_engine_smith::charter(&producer);
    assert_eq!(charter.mode, smith_domain_run::Mode::Finite);
    assert!(charter.grants.tools.modify);
    assert!(charter.grants.deliver.is_some());
}

#[test]
fn a_chats_an_advisors_and_a_reviewers_runs_inspect_alone() {
    let mut configured = defaults();
    for charter in &mut configured.charters {
        charter.policy.modify = true;
    }
    let (mut world, chat) = world_with(&configured);
    let tree = tree(&mut world, &chat);
    for task in [tree.chat, tree.advisor, tree.first_workers[2]] {
        let assignment = world.assigned.iter().find(|run| run.task == task).expect("the role ran");
        assert!(assignment.run.policy.modify, "the rail holds with modification requested");
        let charter = temper_engine_smith::charter(assignment);
        assert!(charter.grants.deliver.is_none(), "task {task}");
        assert!(!charter.grants.tools.modify, "task {task}");
    }
    world.close();
}

/// Smith rounds each completion's combined input/output charge upward once
/// (smith's domain/session.md, 6; smith-domain-session's record.rs).
fn charge(turns: u64, model: &engine::Model) -> u64 {
    let completion = (TOKENS_PER_TURN * model.input_price + OUTPUT_PER_TURN * model.output_price)
        .div_ceil(u64::from(model.price_unit))
        .max(1);
    turns * completion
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

fn admitted(world: &World, task: u64) -> engine::Assignment {
    let row = record(world, task);
    assert!(
        !matches!(row.phase, tasks::Phase::Held { .. }),
        "task {task} run held: {:?}; budget={}, spent={}, spent_below={}, reserved={}",
        row.phase,
        row.numbers.budget,
        row.numbers.spent,
        row.numbers.spent_below,
        row.numbers.reserved
    );
    let run = world
        .assigned
        .iter()
        .rev()
        .find(|run| run.task == task)
        .unwrap_or_else(|| panic!("task {task} run not assigned: {:?}; numbers={:?}", row.phase, row.numbers))
        .clone();
    assert!(
        matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { attempt }) if attempt == run.attempt),
        "task {task} has no running attempt: {:?}; numbers={:?}",
        row.phase,
        row.numbers
    );
    run
}

fn advance(world: &mut World) {
    world.advance_ticks(STEPS);
}

fn call(world: &mut World, run: &engine::Assignment, tool: engine::Tool) -> engine::CallAnswer {
    let before = world.answers.len();
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        FIRST_CALL + u64::try_from(before).expect("bounded calls"),
        engine::Call {
            completion: u32::try_from(before).expect("bounded calls").checked_add(1).expect("bounded call identity"),
            position: 1,
            tool,
        },
    );
    world.send(event);
    for _ in 0..STEPS {
        world.tick();
        if world.answers.len() > before {
            return world.answers[before].clone();
        }
    }
    panic!("task {} call unanswered: {:?}", run.task, world.call_errors);
}

fn delegated(world: &mut World, run: &engine::Assignment, tool: engine::Tool) -> u64 {
    let answer = call(world, run, tool);
    let engine::CallAnswer::Delegated(made) = answer else {
        panic!("task {} delegation: {answer:?}; numbers={:?}", run.task, record(world, run.task).numbers)
    };
    assert_eq!(made.len(), 1);
    made[0].task
}

fn goal(world: &mut World, run: &engine::Assignment, advisor: bool) -> u64 {
    delegated(
        world,
        run,
        engine::Tool::Goal {
            work: engine::RoleWork::default(),
            recipe: None,
            agree: !advisor,
            words: WORK_WORDS.into(),
            advisor,
        },
    )
}

fn answer(world: &mut World, run: &engine::Assignment, turns: u64, end: tasks::End) {
    answer_parts(world, run, turns, end, engine::Parts::none());
}

fn answer_parts(world: &mut World, run: &engine::Assignment, turns: u64, end: tasks::End, parts: engine::Parts) {
    // Like park_chat, consume the assignment's inbox in a recorded turn before
    // answering. An unread result otherwise wakes W while its old writer is Lost.
    let read = run
        .messages
        .iter()
        .map(|word| word.number)
        .chain(world.delivered_messages.get(&(run.task, run.attempt)).into_iter().flatten().copied())
        .max();
    let spent = charge(turns, &run.run.policy.model);
    let body = match &end {
        tasks::End::Finished { result: tasks::TaskResult::Report { words, .. }, .. } => words.as_ref(),
        _ => b"Read messages",
    };
    world.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, spent, read, body));
    world.until(Until::Ready);
    let mut event = world.protocol.answer(CHANNEL, run.task, run.attempt, spent, end, parts);
    let engine::Event::Worker(engine::WorkerInput::Link {
        link: engine::Link::Up { up: host::LinkUp::Answer { answer, .. }, .. },
        ..
    }) = &mut event
    else {
        unreachable!("scripted worker answer")
    };
    answer.read = read.map(Token::new);
    answer.turns = 1;
    world.send(event);
    // The following scene consumes the answer's durable result or next run.
    // Drain those immediate consequences, not an unrelated timer horizon.
    world.oracle_settle();
}

fn report(world: &mut World, run: &engine::Assignment, turns: u64, words: &[u8]) {
    answer(
        world,
        run,
        turns,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
    );
}

fn has_report(world: &World, task: u64, from: u64, words: &[u8]) -> bool {
    record(world, task).inbox.iter().any(|word| {
        word.from == tasks::Party::Task(from)
            && word.kind == tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) })
            && word.words.as_ref() == words
    })
}

fn next_child(world: &World, parent: u64, after: u64) -> u64 {
    world
        .store
        .rows
        .range((
            std::ops::Bound::Excluded(Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(after)))),
            std::ops::Bound::Included(Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(u64::MAX)))),
        ))
        .find_map(|(_, stored)| match stored {
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))
                if row.requester == tasks::Party::Task(parent) =>
            {
                Some(row.number)
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "task {parent} has no next child after {after}; phase={:?}; numbers={:?}",
                record(world, parent).phase,
                record(world, parent).numbers
            )
        })
}

fn pushed(world: &mut World, run: &engine::Assignment, turns: u64, head: u64) {
    answer_parts(
        world,
        run,
        turns,
        tasks::End::Finished {
            result: tasks::TaskResult::Change {
                raised: Box::new([]),
                title: jig_domain_tasks::ChangeTitle::new(b"Change".as_slice().into()),
                connector: FORGE,
                kind: 2,
                resource: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                words: b"pushed".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts {
            documents: None,
            copy: None,
            saved: None,
            pushed: Box::new([forge_top::Pushed {
                tag: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                commit: translate::commit(head),
                checked: true,
            }]),
            preparation: None,
        },
    );
}

fn landed(world: &World, task: u64) -> bool {
    world
        .store
        .change_hot(task)
        .is_some_and(|row| matches!(row.change.state, temper_engine_domain_forge_change::State::Landed { .. }))
}

fn land_change(world: &mut World, work: &engine::Assignment) -> (u64, [u64; 3]) {
    land_change_with_words(world, work, b"Small fix")
}

fn land_change_with_words(world: &mut World, work: &engine::Assignment, words: &[u8]) -> (u64, [u64; 3]) {
    let change = delegated(
        world,
        work,
        engine::Tool::Change { changes: Box::new([engine::ChangeCall::words(words.into(), None)]) },
    );
    answer(world, work, WORK_TURNS, tasks::End::Parked);
    assert_eq!(
        record(world, work.task).phase,
        tasks::Phase::Active(tasks::Active::Idle),
        "the goal waits while its change runs"
    );
    let producer_task = next_child(world, change, change);
    let producer = admitted(world, producer_task);
    let branch = producer.workspace.repositories[0].push.clone().expect("producer branch");
    let raw::Answer::Commit(base) =
        world.external(1, raw::Op::Read(raw::Read::Branch { branch: b"main".as_slice().into() }))
    else {
        panic!("landing branch head")
    };
    let head = world.worker_commit(base, b"file", b"first version");
    world.run_push(&producer, &branch, head, 1);
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            description: Box::new([]),
            link: Box::new([]),
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Failed,
        }),
    );
    pushed(world, &producer, PRODUCER_TURNS, head);
    let repair_task = next_child(world, change, producer_task);
    let repair = admitted(world, repair_task);
    let head = world.worker_commit(head, b"file", b"repaired");
    world.run_push(&repair, &branch, head, 1);
    world.external(
        1,
        raw::Op::Write(raw::Write::Status {
            description: Box::new([]),
            link: Box::new([]),
            commit: head,
            context: b"build".as_slice().into(),
            state: raw::Check::Passed,
        }),
    );
    pushed(world, &repair, REPAIR_TURNS, head);
    let review_task = next_child(world, change, repair_task);
    let review = admitted(world, review_task);
    answer(
        world,
        &review,
        REVIEW_TURNS,
        tasks::End::Finished {
            result: tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"Approved".as_slice().into(),
            },
            cancel_delegates: false,
        },
    );
    assert!(landed(world, change), "change {change} lands after CI repair and agent approval");
    (change, [producer_task, repair_task, review_task])
}

#[test]
fn b2s_tree_admits_every_run_under_the_stock() {
    // A goal has half of a 24K chat, and each change half of what the goal has left
    // (domain/agent/tools-change.md, 1): its three runs, a producer, a repair and a review.
    const WORK_RUNS: u64 = 7;
    const CHANGE_RUNS: u64 = 3;
    let (mut world, chat) = stock_world();
    let tree = tree(&mut world, &chat);
    let defaults = defaults();
    let k = defaults.rules.maximum_run_spend;
    let c = defaults.rules.minimum_run_spend / u64::from(defaults.charters[0].policy.reserve_turns + 1);
    assert!(record(&world, tree.work).numbers.budget >= WORK_RUNS * k);
    for change in [tree.first, tree.second] {
        assert!(record(&world, change).numbers.budget >= CHANGE_RUNS * k);
    }
    println!("stock C={c}, K={k}");
    for (name, task) in
        [("chat", tree.chat), ("W", tree.work), ("V", tree.advisor), ("C1", tree.first), ("C2", tree.second)]
    {
        let numbers = &record(&world, task).numbers;
        println!("{name}: budget={}, spent={}, spent_below={}", numbers.budget, numbers.spent, numbers.spent_below);
    }
}

struct Tree {
    chat: u64,
    work: u64,
    advisor: u64,
    first: u64,
    second: u64,
    first_workers: [u64; 3],
    second_workers: [u64; 3],
}

fn agree_plan(world: &mut World, owner: u64, work: &engine::Assignment) {
    let question = ask_plan(world, owner, work);
    answer(world, work, WORK_TURNS, tasks::End::Parked);
    assert_eq!(record(world, work.task).phase, tasks::Phase::Active(tasks::Active::Idle), "wait for the plan's answer");
    let owner = owner_turn(world, owner);
    assert_eq!(record(world, work.task).phase, tasks::Phase::Active(tasks::Active::Idle), "reading does not end work");
    owner_answers(world, &owner, work.task, question, GO_AHEAD);
    answer(world, &owner, CHAT_TURNS, tasks::End::Parked);
    assert!(
        record(world, work.task).inbox.iter().any(|word| {
            word.from == tasks::Party::Task(owner.task)
                && word.kind == tasks::MessageKind::Answer { question }
                && word.words.as_ref() == GO_AHEAD
        }),
        "the live goal receives its plan's answer"
    );
}

fn owner_turn(world: &mut World, owner: u64) -> engine::Assignment {
    if !matches!(record(world, owner).phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
        review_person(
            world,
            189,
            people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Message {
                    task: owner,
                    kind: jig_domain_contract::ops::MessageKind::Words,
                    words: b"Review the plan.".as_slice().into(),
                },
            ),
        );
        advance(world);
    }
    admitted(world, owner)
}

fn owner_answers(world: &mut World, owner: &engine::Assignment, task: u64, question: u64, words: &[u8]) {
    let reply = call(
        world,
        owner,
        engine::Tool::Message { target: task, form: engine::MessageForm::Answer { question }, words: words.into() },
    );
    assert!(matches!(reply, engine::CallAnswer::Sent { .. }), "coordinator answers: {reply:?}");
}

fn tree(world: &mut World, chat: &engine::Assignment) -> Tree {
    let chat = admitted(world, chat.task);
    let work_task = goal(world, &chat, false);
    answer(world, &chat, CHAT_TURNS, tasks::End::Parked);
    let work = admitted(world, work_task);
    let advisor_task = goal(world, &work, true);
    assert_eq!(
        record(world, advisor_task).tracked,
        None,
        "the work goal sets advisor: true, making an untracked survey rather than another work goal"
    );
    answer(world, &work, WORK_TURNS, tasks::End::Parked);
    let advisor = admitted(world, advisor_task);
    assert!(matches!(call(world, &advisor, engine::Tool::ReadForge {
        repository: forge_world::REPO, read: skein_forge::api::Read::Branch { branch: b"main".as_slice().into() },
    }), engine::CallAnswer::ForgeRead(result) if result.is_ok()));
    report(world, &advisor, ADVISOR_TURNS, ADVISOR_REPORT);
    assert!(has_report(world, work_task, advisor_task, ADVISOR_REPORT), "advisor report reaches work");
    let work = admitted(world, work_task);
    agree_plan(world, chat.task, &work);
    let work = admitted(world, work_task);
    let (first, first_workers) = land_change(world, &work);
    let work = admitted(world, work_task);
    let (second, second_workers) = land_change(world, &work);
    assert!(second > first, "C2 is created after C1's Landed was asserted");
    let work = admitted(world, work_task);
    report(world, &work, WORK_TURNS, WORK_REPORT);
    assert!(has_report(world, chat.task, work_task, WORK_REPORT));
    let chat = admitted(world, chat.task);
    report(world, &chat, CHAT_TURNS, CHAT_REPORT);
    assert!(matches!(&record(world, work_task).phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. })) if words.as_ref() == WORK_REPORT));
    assert!(matches!(&record(world, chat.task).phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. })) if words.as_ref() == CHAT_REPORT));
    Tree { chat: chat.task, work: work_task, advisor: advisor_task, first, second, first_workers, second_workers }
}

#[test]
fn an_advisors_report_at_the_deployments_result_bound_reaches_the_work() {
    let (mut world, chat) = stock_world();
    let work_task = goal(&mut world, &chat, false);
    answer(&mut world, &chat, CHAT_TURNS, tasks::End::Parked);
    let work = admitted(&world, work_task);
    let advisor_task = goal(&mut world, &work, true);
    answer(&mut world, &work, WORK_TURNS, tasks::End::Parked);
    let advisor = admitted(&world, advisor_task);
    let report_bytes = world.env.limits.tasks.result_bytes;
    let words = vec![b'x'; usize::try_from(report_bytes).expect("result byte bound")];
    report(&mut world, &advisor, ADVISOR_TURNS, &words);
    assert!(
        has_report(&world, work_task, advisor_task, &words),
        "advisor {advisor_task}'s {report_bytes}-byte report must reach work {work_task} whole; contract={:?}; phase={:?}; numbers={:?}",
        record(&world, advisor_task).contract,
        record(&world, advisor_task).phase,
        record(&world, advisor_task).numbers
    );
}

#[test]
fn b2s_tree_fits_the_boxs_limits() {
    let (mut world, chat) = stock_world();
    tree(&mut world, &chat);
}

struct ReadRow {
    name: &'static str,
    task: u64,
    ancestors: Vec<u64>,
    joins: u32,
    requester: Option<u64>,
}

fn read_rows(tree: &Tree) -> Vec<ReadRow> {
    // Each isolated row spends one lookup plus its zero to three task ancestors.
    const CHAT_JOINS: u32 = 1;
    const WORK_JOINS: u32 = 2;
    const CHANGE_JOINS: u32 = 3;
    const WORKER_JOINS: u32 = 4;
    let mut rows = vec![
        ReadRow { name: "chat", task: tree.chat, ancestors: vec![], joins: CHAT_JOINS, requester: None },
        ReadRow {
            name: "W",
            task: tree.work,
            ancestors: vec![tree.chat],
            joins: WORK_JOINS,
            requester: Some(tree.chat),
        },
        ReadRow {
            name: "V",
            task: tree.advisor,
            ancestors: vec![tree.work, tree.chat],
            joins: CHANGE_JOINS,
            requester: Some(tree.work),
        },
        ReadRow {
            name: "C1",
            task: tree.first,
            ancestors: vec![tree.work, tree.chat],
            joins: CHANGE_JOINS,
            requester: Some(tree.work),
        },
        ReadRow {
            name: "C2",
            task: tree.second,
            ancestors: vec![tree.work, tree.chat],
            joins: CHANGE_JOINS,
            requester: Some(tree.work),
        },
    ];
    for (change, workers, names) in [
        (tree.first, tree.first_workers, ["C1 producer", "C1 repairer", "C1 reviewer"]),
        (tree.second, tree.second_workers, ["C2 producer", "C2 repairer", "C2 reviewer"]),
    ] {
        for (task, name) in workers.into_iter().zip(names) {
            rows.push(ReadRow {
                name,
                task,
                ancestors: vec![change, tree.work, tree.chat],
                joins: WORKER_JOINS,
                requester: Some(change),
            });
        }
    }
    rows
}

fn stored_page(
    world: &mut World,
    person: u64,
    scope: reads::Scope,
    after: Option<reads::Position>,
) -> (Box<[reads::Row]>, Option<reads::Position>) {
    let result = world.party_load(person, scope, after);
    let engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) = result else {
        panic!("served whole: {result:?}")
    };
    (rows, next)
}

fn row_joins(row: &reads::Row, expected: &ReadRow) -> u32 {
    assert_eq!(row.owner.as_ref().expect("owner").number, expected.task, "{}", expected.name);
    assert_eq!(row.ancestors.as_ref(), expected.ancestors, "{}", expected.name);
    assert_eq!(row.linked.iter().map(|task| task.number).collect::<Vec<_>>(), expected.ancestors, "{}", expected.name);
    assert!(row.unjoined.is_none(), "{} has all its joins", expected.name);
    // Task points join their terminal, and histories/indexes join their owner.
    let joins = LOOKUP_JOINS + u32::try_from(row.linked.len()).expect("bounded row links");
    assert_eq!(joins, expected.joins, "{}", expected.name);
    joins
}

fn task_document(answer: reads::Answer) -> Box<documents::Task> {
    match answer {
        reads::Answer::Document(value) => {
            let documents::Document::Task(task) = *value else { panic!("task document") };
            task
        }
        reads::Answer::Ended(value) => {
            let reads::EndedValue::Task { document, .. } = value.value else { panic!("historical task") };
            document
        }
        other => panic!("served task: {other:?}"),
    }
}

fn ended_row(world: &mut World, person: u64, parent: u64, expected: &ReadRow) -> u32 {
    let scope = reads::Scope::EndedDelegates { task: parent };
    let mut after = None;
    for _ in 0..world.env.limits.tasks.tree_tasks {
        let from = after.clone().map(|after| reads::Cursor::Store { scope: scope.clone(), after: Some(after) });
        let answer = world.party_read(reads::Read::EndedDelegates { task: parent, from });
        let reads::Answer::Page(page) = answer else { panic!("ended delegates served: {answer:?}") };
        let (rows, next) = stored_page(world, person, scope.clone(), after);
        let numbers = page
            .rows
            .iter()
            .map(|row| {
                let reads::PageRow::EndedDelegate(row) = row else { panic!("ended delegate") };
                row.chip.number
            })
            .collect::<Vec<_>>();
        assert_eq!(numbers, rows.iter().map(|row| row.owner.as_ref().expect("owner").number).collect::<Vec<_>>());
        assert!(!page.cut);
        for row in &rows {
            if row.owner.as_ref().expect("owner").number == expected.task {
                let owner = row.owner.as_ref().expect("ended owner");
                assert!(matches!(owner.phase, tasks::Phase::Ended(_)));
                // An ended conversation also joins its requester's read position,
                // including a missing position; read that flag from the served owner.
                return row_joins(row, expected) + u32::from(owner.flags.conversation);
            }
        }
        after = next;
        assert!(after.is_some(), "{} is in its requester's ended delegates", expected.name);
    }
    panic!("ended delegates within the tree bound");
}

#[test]
fn every_row_of_b2s_tree_reads_whole_on_standard() {
    let (mut world, chat) = stock_world();
    let tree = tree(&mut world, &chat);
    let joins = temper_engine_domain_world::forge_routes::box_joins();
    let standard = jig_protocol_config::stock().store.joins;
    assert_eq!(joins, standard);
    assert_eq!(standard, 16, "Standard's stock join bound");
    assert_eq!(world.store.read_joins(), joins, "the real store uses the box allowance");
    let tasks::Party::Person(person) = record(&world, tree.chat).requester else { panic!("the person's chat") };
    let lines = box_limits().documents.lines;
    assert_eq!(lines, 16, "the box's document-line bound");
    assert_eq!(world.env.limits.documents.lines, lines);
    let lines = usize::try_from(lines).expect("bounded document lines");
    for expected in read_rows(&tree) {
        // Owner membership permits the person to read all eleven tasks in this tree.
        let document = task_document(world.party_read(reads::Read::Task { task: expected.task }));
        assert_eq!(document.chip.number, expected.task);
        if let Some(requester) = expected.requester {
            assert_eq!(document.requester, tasks::Party::Task(requester));
            assert_eq!(document.chip.phase, documents::PhaseLine::Ended);
            assert!(document.delegates.is_empty());
            assert!(document.result.is_some());
        }
        // Documents display lineage root first; inspect nearest first to verify
        // that their separate line bound keeps the closest ancestors.
        let mut lineage = document.lineage.iter().map(|chip| chip.number).collect::<Vec<_>>();
        lineage.reverse();
        let expected_lineage = expected.ancestors.iter().take(lines).copied().collect::<Vec<_>>();
        // Reviewers' five parameters share the lineage's receiving bound.
        let parameters = record(&world, expected.task).spec.parameters.len();
        assert_eq!(
            usize::try_from(document.spec.parameters.len()).expect("bounded parameters"),
            parameters.min(lines),
            "{} document parameters",
            expected.name
        );
        let parameters_cut = parameters > lines;
        assert_eq!(document.spec.cut, parameters_cut, "{} spec lists cut", expected.name);
        assert_eq!(document.cut, expected.ancestors.len() > lines || parameters_cut, "{} document cut", expected.name);
        assert_eq!(lineage, expected_lineage, "{} nearest document ancestors", expected.name);
        let (rows, next) = stored_page(&mut world, person, reads::Scope::Task { task: expected.task }, None);
        assert!(next.is_none());
        let [row] = rows.as_ref() else { panic!("one task point") };
        let point = row_joins(row, &expected);
        let answer = world.party_read(reads::Read::History { task: expected.task, subtree: false, from: None });
        let reads::Answer::Page(page) = answer else { panic!("history served: {answer:?}") };
        assert!(!page.cut);
        let (history, _) =
            stored_page(&mut world, person, reads::Scope::History { task: expected.task, subtree: false }, None);
        assert_eq!(
            usize::try_from(page.rows.len()).expect("bounded history"),
            history.len(),
            "{} history rows",
            expected.name
        );
        for row in &page.rows {
            let task = match row {
                reads::PageRow::History(line) => line.task,
                reads::PageRow::Attempt(line) => line.task,
                reads::PageRow::Hold(line) => line.task,
                other => panic!("history row: {other:?}"),
            };
            assert_eq!(task, expected.task);
        }
        for row in &history {
            row_joins(row, &expected);
        }
        let history_page_joins =
            LOOKUP_JOINS + history.iter().map(|row| u32::try_from(row.linked.len()).expect("bounded row")).sum::<u32>();
        assert!(history_page_joins <= joins);
        let ended = expected.requester.map(|parent| ended_row(&mut world, person, parent, &expected));
        assert!(ended.is_none_or(|count| count <= joins));
        println!(
            "{}#{}: point={point}, history-first-page={history_page_joins} ({} rows), ended-row={ended:?}; ancestors={:?}; document-cut={}, document-nearest={lineage:?}",
            expected.name,
            expected.task,
            history.len(),
            expected.ancestors,
            document.cut
        );
    }
}
#[path = "directory.rs"]
mod directory;

fn questioning_goal() -> (World, engine::Assignment, engine::Assignment, u64) {
    let (mut world, owner) = stock_world();
    let task = goal(&mut world, &owner, false);
    advance(&mut world);
    let work = admitted(&world, task);
    let question = ask_plan(&mut world, owner.task, &work);
    (world, owner, work, question)
}

fn ask_plan(world: &mut World, target: u64, work: &engine::Assignment) -> u64 {
    let engine::CallAnswer::Sent { message, deferred: false, .. } =
        call(world, work, engine::Tool::Message { target, form: engine::MessageForm::Question, words: PLAN.into() })
    else {
        panic!("question sent")
    };
    message
}

fn accepted_chat_work(defaults: &jig_domain_core::settings::Defaults) -> (World, u64, engine::Assignment) {
    use temper_engine_domain_world::starting;
    let world = World::configured_stock_limits(defaults, &model(), &box_limits());
    let (mut world, chat) = started_world_with_words(world, defaults, WORK_WORDS, StartAs::Copy);
    let offer = super::work::offer_for_test(&mut world, &chat, CHAT_EXIT, WORK_WORDS);
    let accepted = starting::application(
        &mut world,
        180,
        180,
        engine::Application::AcceptOffer(forge_top::AcceptOffer {
            project: PROJECT,
            task: chat.task,
            offer,
            budget: forge_top::OpenBudget::Amount(11 * defaults.rules.maximum_run_spend),
        }),
    );
    let engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferStarted { task, .. }) = accepted else {
        panic!("accepted the plan offer: {accepted:?}");
    };
    advance(&mut world);
    let work = admitted(&world, task);
    assert_eq!(record(&world, task).requester, tasks::Party::Task(chat.task));
    assert_ne!(chat.charter, engine::room::COPY_CHAT_CHARTER, "the person's questions need an unlisted chat");
    (world, chat.task, work)
}

fn questioning_chat_work() -> (World, engine::Assignment, engine::Assignment, u64) {
    let (mut world, chat, work) = accepted_chat_work(&defaults());
    let question = ask_plan(&mut world, chat, &work);
    for _ in 0..STEPS {
        world.tick();
        if matches!(record(&world, chat).phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
            let chat = admitted(&world, chat);
            return (world, chat, work, question);
        }
    }
    panic!("the chat did not hear its accepted work's question");
}

fn assert_person_can_read_plan(world: &mut World, chat: u64, message: u64) {
    let reads::Answer::Page(inbox) = world.party_read(reads::Read::Inbox {
        group: reads::Group::Questions,
        filter: reads::Filter { project: Some(PROJECT), goal: None },
        from: None,
    }) else {
        panic!("person's question inbox")
    };
    assert!(inbox.rows.as_slice().iter().any(|row| matches!(row,
        reads::PageRow::Inbox(entry) if entry.object == documents::InboxObject::Question { message })));
    let reads::Answer::Document(document) = world.party_read(reads::Read::Question { task: chat, message }) else {
        panic!("person can read the reserve question")
    };
    let documents::Document::Question(question) = document.as_ref() else { panic!("question document") };
    assert_eq!(question.words.bytes.as_ref(), PLAN);
}

fn person_answers(world: &mut World, chat: u64, question: u64) {
    person_answers_with(world, chat, question, GO_AHEAD);
}

pub(super) fn person_answers_with(world: &mut World, chat: u64, question: u64, words: &[u8]) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
                jig_domain_contract::ops::Op::Message {
                    task: chat,
                    words: words.into(),
                    kind: jig_domain_contract::ops::MessageKind::Answer { question },
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(ANSWER_KEY))),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [ANSWER_KEY; 16],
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
    advance(world);
}

#[test]
fn a_chats_forged_answer_is_refused_by_name() {
    let (mut world, chat, work, question) = questioning_chat_work();
    // The goal was position one in this completion. The forged answer is a
    // distinct second call, so the committed-call replay rail cannot mask it.
    let before = world.answers.len();
    let event = world.protocol.call(
        CHANNEL,
        chat.task,
        chat.attempt,
        FIRST_CALL + u64::try_from(before).expect("bounded calls"),
        engine::Call {
            completion: 1,
            position: 2,
            tool: engine::Tool::Message {
                target: work.task,
                form: engine::MessageForm::Answer { question },
                words: GO_AHEAD.into(),
            },
        },
    );
    world.send(event);
    advance(&mut world);
    let refused = world.answers.get(before).expect("committed refusal");
    assert!(
        matches!(refused, engine::CallAnswer::MessageRefused(problem)
        if problem.why == tasks::Refusal::PersonAnswers { question }),
        "{refused:?}"
    );
    let rendered = temper_engine_smith::answer(refused);
    assert!(rendered.error());
    assert_eq!(
        rendered.text(),
        format!("Refused: task {} your person answers question {question} in their inbox", work.task).as_bytes()
    );
    assert_eq!(record(&world, work.task).questions.len(), 1);
    assert!(!record(&world, work.task).inbox.iter().any(|word| matches!(word.kind, tasks::MessageKind::Answer { .. })));

    answer(&mut world, &work, WORK_TURNS, tasks::End::Parked);
    let other = start_legacy_chat(&mut world, &defaults(), 181, b"Help with an unrelated task");
    assert_ne!(other.task, chat.task);
    assert!(record(&world, other.task).flags.conversation);
    assert_eq!(record(&world, other.task).requester, record(&world, chat.task).requester);
    let refused = call(
        &mut world,
        &other,
        engine::Tool::Message {
            target: work.task,
            form: engine::MessageForm::Answer { question },
            words: GO_AHEAD.into(),
        },
    );
    assert!(
        matches!(&refused, engine::CallAnswer::ToolDenied { findings, .. }
        if findings.as_ref() == [jig_domain_authority::Finding::Reference]),
        "{refused:?}"
    );
    assert_eq!(record(&world, work.task).questions[0].number, question);
    assert!(!record(&world, work.task).inbox.iter().any(|word| matches!(word.kind, tasks::MessageKind::Answer { .. })));
}

#[test]
fn the_persons_inbox_answer_reaches_the_goal_with_no_chat_call() {
    let (mut world, chat, work, question) = questioning_chat_work();
    assert_person_can_read_plan(&mut world, chat.task, question);
    let calls = world.answers.len();
    person_answers(&mut world, chat.task, question);
    assert_eq!(world.answers.len(), calls, "no model host call relays approval");
    assert!(record(&world, work.task).inbox.iter().any(|word| word.from == tasks::Party::Task(chat.task)
        && word.kind == tasks::MessageKind::Answer { question }
        && word.words.as_ref() == GO_AHEAD));
    assert!(record(&world, work.task).questions.is_empty());
    let notice = record(&world, chat.task)
        .inbox
        .iter()
        .find(|word| word.kind == tasks::MessageKind::QuestionAnswered { question })
        .expect("the chat hears which question its person answered");
    assert_eq!(notice.words.as_ref(), GO_AHEAD);
    assert_eq!(
        engine::inbox_words(chat.task, notice).as_ref(),
        [format!("Person answered task {}'s question {question} in their inbox; task {} has the answer and does the work:\n", work.task, work.task).as_bytes(), GO_AHEAD].concat().as_slice()
    );
}

#[test]
fn a_goals_early_finish_parks_until_the_answer_then_lands() {
    let (mut world, chat, work, question) = questioning_goal();
    answer(&mut world, &chat, CHAT_TURNS, tasks::End::Parked);
    report(&mut world, &work, WORK_TURNS, b"Too early");
    assert_eq!(record(&world, work.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(record(&world, work.task).questions[0].number, question);
    assert_eq!(world.merges, 0);
    let assignments = world.assigned.len();
    advance(&mut world);
    assert_eq!(world.assigned.len(), assignments, "no run before the answer");
    let owner = owner_turn(&mut world, chat.task);
    owner_answers(&mut world, &owner, work.task, question, GO_AHEAD);
    answer(&mut world, &owner, CHAT_TURNS, tasks::End::Parked);
    let resumed = admitted(&world, work.task);
    assert!(resumed.attempt > work.attempt);
    assert!(resumed.run.policy.resume, "the stock charter resumes its transcript");
    let (change, _) = land_change(&mut world, &resumed);
    assert!(landed(&world, change));
    let resumed = admitted(&world, work.task);
    report(&mut world, &resumed, WORK_TURNS, WORK_REPORT);
    assert!(matches!(record(&world, work.task).phase, tasks::Phase::Ended(tasks::Ending::Done(_))));
}

#[test]
fn an_agreed_goal_finishing_before_asking_is_parked_then_woken_and_asks() {
    // This story uses a writable run branch to exercise the writer across the wake.
    let mut configured = defaults();
    configured.charters[0].policy.modify = true;
    let (mut world, chat) = world_with(&configured);
    let task = goal(&mut world, &chat, false);
    advance(&mut world);
    let work = admitted(&world, task);
    answer(&mut world, &chat, CHAT_TURNS, tasks::End::Parked);
    // A prepared worker creates its run branch even though the plan changes no files.
    // Report its unchanged head so the immediate next run can take the writer.
    let repository = &work.workspace.repositories[0];
    let branch = repository.push.clone().expect("goal's prepared branch");
    let tag = repository.tag;
    let raw::Answer::Commit(head) =
        world.external(1, raw::Op::Read(raw::Read::Branch { branch: b"main".as_slice().into() }))
    else {
        panic!("base head")
    };
    world.run_push(&work, &branch, head, 2);
    answer_parts(
        &mut world,
        &work,
        WORK_TURNS,
        tasks::End::Finished {
            result: tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"Here is my plan, before asking".as_slice().into(),
            },
            cancel_delegates: false,
        },
        engine::Parts {
            documents: None,
            copy: None,
            saved: None,
            pushed: Box::new([forge_top::Pushed { tag, commit: translate::commit(head), checked: true }]),
            preparation: None,
        },
    );
    let resumed = admitted(&world, task);
    assert!(resumed.attempt > work.attempt);
    assert!(resumed.run.policy.resume);
    let notice =
        resumed.messages.iter().find(|word| word.kind == tasks::MessageKind::QuestionOwed).expect("owing notice");
    assert_eq!(
        engine::inbox_words(chat.task, notice).as_ref(),
        b"You owe your requester a question: ask your plan with message, as a question, and wait."
    );
    assert!(matches!(
        call(
            &mut world,
            &resumed,
            engine::Tool::Message { target: chat.task, form: engine::MessageForm::Question, words: PLAN.into() }
        ),
        engine::CallAnswer::Sent { .. }
    ));
    assert!(record(&world, task).asked_requester);
    assert_eq!(world.merges, 0);
}

// Use Smith's typed run boundary to spend the coordinator's ordinary turns,
// take its finishing reserve and ask through its real named-call admission.
fn reserve_message(
    charter: smith_domain_run::Charter,
    input: &[u8],
) -> (smith_domain_run::CallName, smith_domain_run::HostInput) {
    use skein_lib::{Env, Queue, ReplyTo, Time, Wall};
    use smith_domain_run as run;
    let ordinary = charter.budget.turns - charter.reserve.turns;
    let tool = charter
        .grants
        .host_tools
        .iter()
        .find(|tool| tool.name.as_ref() == b"message")
        .expect("coordinator's message tool");
    let effect = tool.effect;
    let mut limits = smith_agent_world::Settings::calm(713).limits.run;
    limits.budget = charter.budget;
    limits.host_tools = u32::try_from(charter.grants.host_tools.len()).expect("stock tool count");
    limits.brief_sections = u32::try_from(charter.brief.sections.len()).expect("stock sections");
    limits.host_input_bytes = limits.host_input_bytes.max(u32::try_from(input.len()).expect("question bytes"));
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut domain = run::Domain::new(&env.limits, true, 713);
    let mut out = Queue::uncapped();
    run::step(
        &mut domain,
        &env,
        run::Event::Start {
            tell_parts: false,
            messages: Box::new([]),
            window: run::Window { turns: u32::MAX, bytes: u64::MAX, largest_turn: 1 },
            reply_to: ReplyTo::new(Token::new(1)),
            host_run: Token::new(1),
            identity: None,
            activation: 1,
            charter,
            workspace: None,
            transcript: None,
            resumed: false,
        },
        &mut out,
    );
    assert!(matches!(out.pop(), Some(run::Request::Admitted { .. })), "the coordinator's run is admitted");
    let opening = out.pop();
    let Some(run::Request::Open { conversation, .. }) = opening else {
        panic!("the coordinator's run opens: {opening:?}")
    };
    run::step(&mut domain, &env, run::Event::Started { conversation, peer: Token::new(2) }, &mut out);
    for turn in 1..=ordinary + 1 {
        let permit = run::completion_permit(&mut domain, conversation, env.now, run::Most::Unreserved);
        if turn <= ordinary {
            assert!(matches!(permit, run::CompletionPermit::Allowed), "ordinary turn {turn}: {permit:?}");
        } else {
            assert!(matches!(permit, run::CompletionPermit::Final { .. }), "reserve turn: {permit:?}");
        }
        let owner = Token::new(u64::from(turn));
        assert_eq!(run::reserve(&mut domain, conversation, owner, run::Most::Unreserved), Ok(()));
        assert!(run::settle_reservation(&mut domain, conversation, owner, 0));
        run::step(
            &mut domain,
            &env,
            run::Event::Used { conversation, spend: run::Spend { turns: 1, ..run::Spend::ZERO } },
            &mut out,
        );
    }
    let name = run::CallName { activation: 1, completion: ordinary + 1, position: 1 };
    run::step(
        &mut domain,
        &env,
        run::Event::Delegated {
            held: None,
            conversation,
            call: Token::new(20),
            name,
            ask: run::Ask::Host {
                tool: b"message".as_slice().into(),
                effect,
                input: run::HostInput::attested(input.into()).expect("question input"),
            },
            deadline: env.now.saturating_add(Duration::from_secs(30)),
        },
        &mut out,
    );
    while let Some(request) = out.pop() {
        if let run::Request::HostCall { name, ask: run::HostAsk::Tool { input, tool, .. }, .. } = request {
            assert_eq!(tool.as_ref(), b"message");
            return (name, input);
        }
        assert!(!matches!(request, run::Request::Return { .. }), "reserve question refused: {request:?}");
    }
    panic!("Smith must admit the reserve question");
}

#[test]
fn an_agreed_goal_asks_in_its_reserve_turn() {
    let mut defaults = defaults();
    let goal = defaults.charters.iter_mut().find(|row| row.number == 5).expect("goal charter");
    goal.policy.turns = 9;
    goal.policy.reserve_turns = 2;
    let (mut world, chat, work) = accepted_chat_work(&defaults);
    let charter = temper_engine_smith::charter(&work);
    assert_eq!((charter.budget.turns, charter.reserve.turns), (9, 2));
    let input = format!(
        r#"{{"target":{chat},"form":"question","words":"{}"}}"#,
        core::str::from_utf8(PLAN).expect("plan text")
    );
    let (name, input) = reserve_message(charter, input.as_bytes());
    assert_eq!(name.completion, 8, "the question uses the reserve, not an ordinary turn");
    let temper_engine_smith::Decoded::Call(decoded) =
        temper_engine_smith::call(name, b"message", &input).expect("message decoded")
    else {
        panic!("message reaches the root")
    };
    let answer = world.scripted_call_at(&work, FIRST_CALL, decoded);
    let engine::CallAnswer::Sent { message, deferred: false, .. } = answer else {
        panic!("reserve question accepted: {answer:?}")
    };
    assert_person_can_read_plan(&mut world, chat, message);
    assert!(record(&world, work.task).asked_requester);
    assert_eq!(world.merges, 0);
}

#[test]
fn an_agreed_goal_changes_once_answered() {
    let (mut world, chat, work, question) = questioning_goal();
    owner_answers(&mut world, &chat, work.task, question, GO_AHEAD);
    answer(&mut world, &chat, CHAT_TURNS, tasks::End::Parked);
    let (change, _) = land_change(&mut world, &work);
    assert!(landed(&world, change));
}

#[test]
fn a_declined_agreed_goal_reports_and_changes_nothing() {
    let (mut world, chat, work, question) = questioning_goal();
    owner_answers(&mut world, &chat, work.task, question, b"No; leave it alone");
    let words = b"Declined; no changes";
    report(&mut world, &work, WORK_TURNS, words);
    assert!(
        matches!(&record(&world, work.task).phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words: result , .. })) if result.as_ref() == words)
    );
    assert!(!world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
        if row.executor() == (tasks::Executor::Procedure { connector: 0, code: 2 }))));
    assert_eq!(world.merges, 0);
}

#[test]
fn a_coordinators_plain_change_request_calls_change() {
    const REQUEST: &[u8] = b"Add CSV export to widget";
    let defaults = defaults();
    let world = World::configured_stock_limits(&defaults, &model(), &box_limits());
    let (mut world, chat) = started_world_with_words(world, &defaults, REQUEST, StartAs::Coordinator);
    assert!(!record(&world, chat.task).spec.asks);
    assert_eq!(record(&world, chat.task).spec.words.as_ref(), REQUEST);
    let (change, _) = land_change_with_words(&mut world, &chat, REQUEST);
    assert_eq!(record(&world, change).requester, tasks::Party::Task(chat.task));
    assert!(landed(&world, change));
    assert_eq!(world.merges, 1);
    let chat = admitted(&world, chat.task);
    report(&mut world, &chat, CHAT_TURNS, b"CSV export landed");
    assert!(matches!(&record(&world, chat.task).phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words , .. })) if words.as_ref() == b"CSV export landed"));
}

#[test]
fn a_stock_chat_reads_an_absent_fix_and_replies_without_a_change() {
    const REQUEST: &[u8] = b"Fix widget's empty search state";
    const CODE: &[u8] = b"fn main() { println!(\"name count\"); }\n";
    const REPLY: &[u8] = b"Widget prints a table; it has no search or empty search state to fix. No files changed.";
    let defaults = defaults();
    let world = World::configured_stock_limits(&defaults, &model(), &box_limits());
    let (mut world, chat) = started_world_with_words(world, &defaults, REQUEST, StartAs::Chat);
    let words = core::str::from_utf8(&chat.run.policy.instructions).expect("stock chat words");
    assert!(words.contains("Read the checkout and\nits project guide"));
    assert!(words.contains("You start nothing yourself."));
    let head =
        fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"file", CODE, 1).expect("table printer");
    let answer = super::change_tool::named_read(&mut world, &chat, 93, b"read_branch", br#"{"branch":"main"}"#);
    let rendered = temper_engine_smith::answer(&answer);
    let digits = engine::commit_text(&translate::commit(head));
    assert!(!rendered.error(), "{answer:?}");
    assert!(rendered.text().windows(digits.len()).any(|part| part == digits.as_ref()));
    let input = format!(r#"{{"head":"{}","path":"file"}}"#, core::str::from_utf8(&digits).expect("commit hex"));
    let answer = super::change_tool::named_read(&mut world, &chat, 94, b"read_file", input.as_bytes());
    let rendered = temper_engine_smith::answer(&answer);
    assert!(!rendered.error(), "{answer:?}");
    assert!(rendered.text().windows(CODE.len()).any(|part| part == CODE));
    // The scripted worker follows the stock instructions using the code it read.
    world.send(protocol::turn(CHANNEL, chat.task, chat.attempt, 1, 0, None, REPLY));
    park_after_turn(&mut world, &chat, None, 1);
    world.advance_ticks(STEPS);
    let reads::Answer::Ended(past) =
        world.party_read(reads::Read::Turn { task: chat.task, attempt: chat.attempt, turn: 1 })
    else {
        panic!("person reads the reply")
    };
    let reads::EndedValue::Turn(turn) = past.value else { panic!("chat turn") };
    assert_eq!(turn.transcript.as_ref(), REPLY);
    assert_eq!(world.assigned.len(), 1, "no change producer was started");
    assert_eq!(world.merges, 0);
    assert_eq!(world.fake.branch(b"org/repo", b"main"), Some(head));
}

#[test]
fn a_goal_parking_after_both_changes_land_is_not_left_idle() {
    let (mut world, chat) = stock_world();
    let task = goal(&mut world, &chat, false);
    answer(&mut world, &chat, CHAT_TURNS, tasks::End::Parked);
    let work = admitted(&world, task);
    agree_plan(&mut world, chat.task, &work);
    let work = admitted(&world, task);
    let (first, _) = land_change(&mut world, &work);
    let work = admitted(&world, task);
    let (second, _) = land_change(&mut world, &work);
    assert!(landed(&world, first));
    assert!(landed(&world, second));
    let work = admitted(&world, task);
    answer(&mut world, &work, WORK_TURNS, tasks::End::Parked);
    assert_ne!(record(&world, task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert!(record(&world, task).inbox.iter().any(|word| word.kind == tasks::MessageKind::NothingAwaited));
}
