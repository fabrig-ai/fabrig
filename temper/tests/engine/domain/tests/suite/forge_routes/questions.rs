//! A change relays its agents' questions (temper/docs/design/domain/forge/change/questions.md, 1).
#[path = "questions/person.rs"]
pub(super) mod person;

use super::*;
use jig_domain_core::test_access;
use temper_engine_domain_forge_change::{Blocked, Route, Stands, State};

const NO_STARTED_FROM: &[u64] = &[];
const TICKS: u32 = 200;
// A complete pair of landings includes fresh reads and queue turns.
const LAND_TICKS: u32 = 1000;
const CHANNEL: Token = Token::new(7);
const QUESTION: &[u8] = b"Which behavior should hold?\nChoose the documented behavior or widen the change.\nI recommend keeping the documented behavior.";
const ANSWER: &[u8] = b"Keep the documented behavior.\nLeave the wider work for later.";
const REPORT_IN_FINISH: &[u8] =
    b"Your report goes in finish; this change takes no words. To ask: message target=this change, form=question.";
const CALL: u64 = 93;
// A requester run reserves 60; the change and its producer share the remainder.
const BUDGET: u64 = 200;
// Keep ordinary relay stories within the stall; the stall story advances the clock.

pub(super) fn plan_world(bound: Option<u32>) -> (World, engine::Assignment) {
    plan_world_with(bound, false)
}

fn plan_world_with(bound: Option<u32>, across: bool) -> (World, engine::Assignment) {
    plan_world_with_limits(bound, &StoryLimits { across, ..StoryLimits::default() }, false)
}

pub(super) fn plan_world_with_limits(
    bound: Option<u32>,
    limits: &StoryLimits,
    silent_ci: bool,
) -> (World, engine::Assignment) {
    plan_world_with_gate(bound, Gate::default(), limits, silent_ci)
}

pub(super) fn plan_world_with_gate(
    bound: Option<u32>,
    gate: Gate,
    timing: &StoryLimits,
    silent_ci: bool,
) -> (World, engine::Assignment) {
    plan_world_with_pull_room(bound, gate, timing, silent_ci, None)
}

fn plan_world_with_pull_room(
    bound: Option<u32>,
    gate: Gate,
    timing: &StoryLimits,
    silent_ci: bool,
    pull_room: Option<u32>,
) -> (World, engine::Assignment) {
    start_plan_world(plan_world_fixture(bound, gate, timing, silent_ci, pull_room), timing.turn)
}

pub(super) fn plan_world_fixture(
    bound: Option<u32>,
    gate: Gate,
    timing: &StoryLimits,
    silent_ci: bool,
    pull_room: Option<u32>,
) -> World {
    let mut world = World::configured_limits(
        true,
        true,
        silent_ci,
        1000,
        gate,
        None,
        StoryLimits { slots: Some(3), questions: bound, stall: Some(Duration::from_secs(3600)), ..timing.clone() },
    );
    // The question and its contract share the required task section.
    world.env.limits.brief.budgets.task = 2048;
    if let Some(bytes) = pull_room {
        world.env.limits.brief.budgets.pull = bytes;
        world.env.limits.brief.read_bytes = world.env.limits.brief.read_bytes.max(bytes);
        world.env.limits.brief.brief_bytes += bytes;
        world.env.limits.forge.brief_bytes = world.env.limits.forge.brief_bytes.max(world.env.limits.brief.read_bytes);
        world.env.limits.journal.result_bytes =
            world.env.limits.journal.result_bytes.max(world.env.limits.brief.brief_bytes);
    }
    let client = world.env.limits.forge.client;
    world.with_forge_client(client)
}

pub(super) fn start_plan_world(world: World, turn: bool) -> (World, engine::Assignment) {
    use temper_engine_domain_world::forge_routes::{
        ChangeOwner, change_method, change_owner_delegate, start_change_owner,
    };
    let bound = world.env.limits.tasks.result_bytes;
    let mut world = change_method(world, ChangeOwner::NestedCoordinators, false, bound);
    let mut hello =
        if turn { super::landing::hello_prepare(3) } else { protocol::hello_slots(CHANNEL, 3, Box::new([])) };
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello: worker, .. }, .. }) =
        &mut hello
    else {
        panic!("hello")
    };
    worker.bounds.message_bytes = world.env.limits.tasks.message_bytes;
    world.send(hello);
    let parent = start_change_owner(
        &mut world,
        92,
        b"Make the agreed fix",
        tasks::TemplateBudget::AsAllowed { cap: Some(BUDGET * 2) },
    );
    let engine::Tool::Delegate { mut batch } =
        change_owner_delegate(&world, &parent, BUDGET + 100, b"Coordinate the agreed work")
    else {
        unreachable!("coordinator delegate")
    };
    batch[0].authority.delegation.tasks = 10;
    let tool = engine::Tool::Delegate { batch };
    call(&mut world, &parent, 90, tool);
    world.until(Until::SecondAssignment);
    let requester = world.assigned.iter().find(|run| run.task != parent.task).expect("requester assigned").clone();
    let turns = live_task(&world, parent.task).turn();
    park_after_turn(&mut world, &parent, None, turns);
    world.until(Until::Ready);
    (world, requester)
}

pub(crate) fn call(world: &mut World, run: &engine::Assignment, number: u64, tool: engine::Tool) {
    let before = world.answers.len() + world.call_errors.len();
    let event = world.protocol.call(
        CHANNEL,
        run.task,
        run.attempt,
        number,
        engine::Call { completion: live_task(world, run.task).turn() + 1, position: 1, tool },
    );
    world.send(event);
    for _ in 0..TICKS {
        world.tick();
        if world.answers.len() + world.call_errors.len() > before && world.store.pending.is_empty() {
            let turn = live_task(world, run.task).turn() + 1;
            let read = match world
                .store
                .rows
                .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(run.task))))
            {
                Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) => {
                    proof.turn.as_ref().and_then(|turn| turn.read)
                }
                _ => None,
            };
            world.send(protocol::turn(CHANNEL, run.task, run.attempt, turn, 0, read, b"Continue the agreed work"));
            for _ in 0..TICKS {
                world.tick();
                if live_task(world, run.task).turn() >= turn && world.store.pending.is_empty() {
                    return;
                }
            }
            panic!(
                "call {number} evidence committed: wanted turn {turn}; row turn {}; phase {:?}; answers {:?}",
                live_task(world, run.task).turn(),
                live_task(world, run.task).phase,
                world.answers
            );
        }
    }
    panic!("call {number} answered: answers={:?}; errors={:?}", world.answers, world.call_errors);
}

pub(super) fn make_change(world: &mut World, requester: &engine::Assignment, number: u64) -> u64 {
    let change = engine::ChangeCall::words(b"Make the agreed fix".as_slice().into(), None);
    call(world, requester, number, engine::Tool::Change { changes: Box::new([change]) });
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else {
        panic!("change made: {:?} {:?}", world.answers, world.call_errors)
    };
    made[0].task
}

pub(super) fn make_raw_change(world: &mut World, owner: &engine::Assignment, number: u64, questions: bool) -> u64 {
    let bound = world.env.limits.tasks.result_bytes;
    let mut member =
        temper_engine_domain_world::forge_routes::scripted_change(world, owner, b"Make the agreed fix", 40, bound);
    let mut parameters = member.spec.parameters.into_vec();
    if questions {
        parameters.push(tasks::Parameter::Number { name: 14, value: 2 });
    }
    member.spec.parameters = parameters.into_boxed_slice();
    call(world, owner, number, engine::Tool::Delegate { batch: Box::new([member]) });
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else {
        panic!("change made: {:?}", world.answers)
    };
    made[0].task
}

pub(crate) fn next_producer(world: &mut World, change: u64) -> engine::Assignment {
    for _ in 0..TICKS {
        if let Some(run) = world.assigned.iter().rev().find(|run| {
            test_access::core(world.root.test_engine())
                .tasks
                .task(run.task)
                .is_some_and(|task| task.requester == tasks::Party::Task(change))
        }) {
            return run.clone();
        }
        world.tick();
    }
    panic!(
        "producer assigned: {:?}",
        world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))) =>
                    Some((row.number, &row.phase, &row.numbers)),
                Record::Core(_) | Record::Forge { .. } => None,
            })
            .collect::<Vec<_>>()
    );
}

pub(super) fn row(world: &World, change: u64) -> forge_top::ChangeRow {
    world.store.change(change).expect("durable change")
}

pub(super) fn replies(world: &World, target: u64, from: u64) -> Vec<&tasks::Word> {
    live_task(world, target).inbox.iter().filter(|word| word.from == tasks::Party::Task(from)).collect()
}

pub(super) fn up_world(bound: Option<u32>) -> (World, engine::Assignment, u64, engine::Assignment) {
    let (mut world, requester) = plan_world(bound);
    let change = make_change(&mut world, &requester, CALL);
    let producer = next_producer(&mut world, change);
    world.until(Until::Ready);
    (world, requester, change, producer)
}

pub(super) fn ask(world: &mut World, producer: &engine::Assignment, change: u64) -> u64 {
    let number = world.restore_delegate_question(producer.task, QUESTION);
    for _ in 0..TICKS {
        world.tick();
        if row(world, change).questions.open.first().is_some_and(|q| q.stands == Stands::Asked)
            && world.store.pending.is_empty()
        {
            return number;
        }
    }
    panic!("question passed up: {:?}", row(world, change));
}

pub(super) fn answer(world: &mut World, requester: &engine::Assignment, change: u64, number: u64) {
    call(
        world,
        requester,
        number,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question: live_task(world, change).questions[0].number },
            words: ANSWER.into(),
        },
    );
}

pub(super) fn finish_producing(world: &mut World, change: u64, producer: &engine::Assignment) {
    temper_engine_domain_world::kinds::produce(world, change, producer);
    for _ in 0..TICKS {
        world.tick();
        if !matches!(row(world, change).change.state, State::Producing { .. }) {
            break;
        }
    }
    assert!(!matches!(row(world, change).change.state, State::Producing { .. }));
}

#[test]
fn a_change_refuses_an_answer_naming_no_open_question() {
    let (mut world, requester, change, producer) = up_world(None);
    let sent = world.answers.len();
    let unopened =
        format!("Task {change} has no question open to you; read_task on task {change} shows its questions.");
    call(
        &mut world,
        &requester,
        CALL + 1,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question: 1 },
            words: ANSWER.into(),
        },
    );
    assert_eq!(world.call_errors.last().map(|error| error.text.as_ref()), Some(unopened.as_bytes()));
    assert_eq!(world.answers.len(), sent);
    let down = ask(&mut world, &producer, change);
    let sent = world.answers.len();
    let up = live_task(&world, change).questions[0].number;
    assert_ne!(up, down);
    let mut expected = format!(
        "Question {down} is not open at task {change}; its question to you is {up}: Which behavior should hold?. Answer it: message target={change}, form=answer, question={up}."
    );
    let bound = usize::try_from(world.env.limits.tasks.message_bytes).unwrap();
    if expected.len() > bound {
        expected.replace_range(bound - "…".len().., "…");
    }
    call(
        &mut world,
        &requester,
        CALL + 2,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Answer { question: down },
            words: ANSWER.into(),
        },
    );
    assert_eq!(world.call_errors.last().map(|error| error.text.as_ref()), Some(expected.as_bytes()));
    assert_eq!(world.answers.len(), sent);
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    assert_eq!(replies(&world, producer.task, change), [] as [&tasks::Word; 0]);
    answer(&mut world, &requester, change, CALL + 3);
    wait_answer(&mut world, producer.task, change);
    let words = replies(&world, producer.task, change);
    assert_eq!(words[0].kind, tasks::MessageKind::Answer { question: down });
    assert_eq!(words[0].words.as_ref(), ANSWER);
}

#[test]
fn a_producers_words_are_refused_by_the_call_and_its_finish_goes_through() {
    let (mut world, _, change, producer) = up_world(None);
    call(
        &mut world,
        &producer,
        CALL + 1,
        engine::Tool::Message {
            target: change,
            form: engine::MessageForm::Words,
            words: b"My report".as_slice().into(),
        },
    );
    assert_eq!(
        world.call_errors.last().map(|error| error.text.as_ref()),
        Some(REPORT_IN_FINISH),
        "the call refuses the report: {:?}",
        world.answers
    );
    assert_eq!(replies(&world, producer.task, change).len(), 0);
    assert_eq!(replies(&world, change, producer.task).len(), 0);
    finish_producing(&mut world, change, &producer);
}

#[test]
fn a_producers_words_found_at_a_step_hear_the_same_words_and_its_finish_goes_through_once_read() {
    let (mut world, _, change, producer) = up_world(None);
    world.restore_delegate_words(producer.task, b"My report");
    for _ in 0..TICKS {
        world.tick();
        if !replies(&world, producer.task, change).is_empty() && world.store.pending.is_empty() {
            break;
        }
    }
    let words = replies(&world, producer.task, change);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].kind, tasks::MessageKind::Words);
    assert_eq!(words[0].words.as_ref(), REPORT_IN_FINISH);
    let read = words[0].number;
    for _ in 0..TICKS {
        world.tick();
        if world
            .delivered_messages
            .get(&(producer.task, producer.attempt))
            .is_some_and(|messages| messages.contains(&read))
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(
        world
            .delivered_messages
            .get(&(producer.task, producer.attempt))
            .is_some_and(|messages| messages.contains(&read)),
        "feedback delivered before its reading turn"
    );
    let turn = live_task(&world, producer.task).turn() + 1;
    world.send(protocol::turn(CHANNEL, producer.task, producer.attempt, turn, 0, Some(read), b"Read the feedback"));
    for _ in 0..TICKS {
        world.tick();
        if live_task(&world, producer.task).inbox.is_empty() && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(live_task(&world, producer.task).inbox.is_empty());
    finish_producing(&mut world, change, &producer);
}

#[test]
fn a_change_with_questions_up_keeps_its_agents_message_family() {
    let (world, _, change, producer) = up_world(None);
    assert_eq!(row(&world, change).questions.route, Route::Up);
    assert_ne!(live_task(&world, producer.task).authority.tools.0 & jig_domain_core::ToolFamilies::JIG.message.0, 0);
}

#[test]
fn a_question_open_past_the_stall_holds_nothing() {
    let (mut world, requester, change, producer) = up_world(None);
    // An indefinite wait's polling must not supply the missing answer wake.
    let stall = world.env.limits.forge.change_policy.stall;
    world.env.limits.forge.queue_window = stall.saturating_add(stall);
    ask(&mut world, &producer, change);
    park_after_turn(&mut world, &producer, None, 0);
    let before_question = row(&world, change).change.since;
    world.advance_to(world.env.now.saturating_add(stall.saturating_add(stall)));
    world.advance_ticks(TICKS);
    assert_eq!(row(&world, change).change.state, State::Producing { requested: true });
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    assert!(!row(&world, change).questions.open.is_empty());
    let answering_at = world.env.wall;
    answer(&mut world, &requester, change, CALL + 1);
    wait_answer(&mut world, producer.task, change);
    world.advance_ticks(TICKS);
    let since = row(&world, change).change.since;
    assert!(since >= answering_at);
    assert!(since > before_question);
    let deadline = since.as_nanos().saturating_add(stall.as_nanos());
    // Leave a minute before the deadline, beyond these ticks' twenty seconds.
    world.advance_to(Time::from_nanos(deadline - Duration::from_secs(60).as_nanos()));
    world.advance_ticks(TICKS);
    assert_eq!(row(&world, change).change.state, State::Producing { requested: true });
    assert!(row(&world, change).change.since >= since);
    world.advance_to(Time::from_nanos(deadline));
    world.advance_ticks(TICKS);
    assert_eq!(row(&world, change).change.state, State::Producing { requested: true });
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
}

#[test]
fn a_producers_question_goes_up_and_the_answer_comes_down() {
    let (mut world, requester, change, producer) = up_world(None);
    let question = ask(&mut world, &producer, change);
    let words = replies(&world, requester.task, change);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].kind, tasks::MessageKind::Question);
    assert_eq!(words[0].words.as_ref(), QUESTION);
    park_after_turn(&mut world, &producer, None, 0);
    answer(&mut world, &requester, change, CALL + 1);
    for _ in 0..TICKS {
        world.tick();
        if !replies(&world, producer.task, change).is_empty() {
            break;
        }
    }
    let words = replies(&world, producer.task, change);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].kind, tasks::MessageKind::Answer { question });
    assert_eq!(words[0].words.as_ref(), ANSWER);
    assert!(live_task(&world, producer.task).questions.is_empty());
    assert!(row(&world, change).questions.open.is_empty());
    for _ in 0..TICKS {
        world.tick();
        if world.assigned.iter().any(|run| run.task == producer.task && run.attempt > producer.attempt) {
            break;
        }
    }
    let resumed = world
        .assigned
        .iter()
        .find(|run| run.task == producer.task && run.attempt > producer.attempt)
        .expect("the producer's next run goes on");
    assert!(
        resumed
            .messages
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Answer { question } && word.words.as_ref() == ANSWER)
    );
}

/// A binary pull file must not make either resolution assignment unsendable.
#[test]
fn a_resolution_with_a_non_text_file_encodes_before_and_after_a_question() {
    // Keep the named line whole, beyond the ordinary relay fixture's tiny room.
    let (mut world, requester) =
        plan_world_with_pull_room(None, Gate::default(), &StoryLimits::default(), false, Some(1024));
    let change = make_change(&mut world, &requester, CALL);
    let producer = next_producer(&mut world, change);
    world.until(Until::Ready);
    temper_engine_domain_world::kinds::produce(&mut world, change, &producer);
    let branch = row(&world, change).branch.clone();
    let landing = row(&world, change).base.clone();
    let previous = world.fake.branch(b"org/repo", &branch).expect("producer head");
    let base = world.fake.branch(b"org/repo", &landing).expect("base head");
    let files = world.files_with(base, &[(b"file", b"small fix"), (b"store/log-1", b"\xff\xfe\x00\x01")]);
    let head =
        fake::merge_commit(&mut world.fake, &world.fake_env.limits, previous, base, files, b"Produce a binary store")
            .expect("producer commits the binary file");
    assert_eq!(
        world.external(2, raw::Op::Git(raw::Git::Push { branch, commit: head, expected: Some(previous) })),
        raw::Answer::Pushed(raw::Pushed::Pushed)
    );
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &landing, b"file", b"base moved", 1)
        .expect("base conflicts with the producer");
    let resolution = super::reviews::next_assignment(&mut world, 3);
    assert!(
        matches!(row(&world, change).delegate, Some((task, temper_engine_domain_forge_change::Delegate::Resolve { .. })) if task == resolution.task)
    );
    encode_resolution_assignment(&resolution);
    let question = ask(&mut world, &resolution, change);
    park_after_turn(&mut world, &resolution, None, 0);
    answer(&mut world, &requester, change, CALL + 1);
    let resumed = super::reviews::next_assignment(&mut world, 4);
    assert_eq!(resumed.task, resolution.task);
    assert!(resumed.attempt > resolution.attempt);
    assert!(resumed.messages.iter().any(|word| word.kind == tasks::MessageKind::Answer { question }));
    encode_resolution_assignment(&resumed);
    let pull = resumed
        .sections
        .iter()
        .find_map(|section| {
            if section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Pull)
                && let engine::BriefBody::Text(words) = &section.body
            {
                Some(words.as_ref())
            } else {
                None
            }
        })
        .expect("resumed pull section");
    assert!(contains(pull, b"File: store/log-1\n[not carried, not text: absent before, blob addec90a42e64feca765d123e18e4603ed982925 after; read it from the repository]\n"), "{}", String::from_utf8_lossy(pull));
    assert!(!contains(pull, b"\xff\xfe\x00\x01"));
    world.close();
}

fn encode_resolution_assignment(run: &engine::Assignment) {
    use temper_engine_service_vocabulary::{assignment, forges::Forges, settings, values::Values};
    let mut forges = Forges::with_capacity(1);
    assert!(forges.insert(settings::Forge {
        log_origins: None,
        mode: forge_top::Mode::Connected,
        number: forge_world::REPO.forge,
        kind: settings::Kind::Forgejo,
        api: jig_protocol_config::Address::Host { name: b"forge.test".as_slice().into(), port: 80 },
        transport: settings::Transport::Plaintext,
        git: b"http://forge.test".as_slice().into(),
        git_program: None,
        web: None,
        app_read_only: false,
        user: 1,
        identity: 1,
    }));
    let mut entries = skein_lib::List::with_capacity(1);
    entries
        .push(smith_protocol_channel::Endpoint {
            name: Box::new([]),
            number: run.run.policy.model.endpoint,
            dialect: run.run.policy.model.dialect,
        })
        .expect("one endpoint");
    let encoding = assignment::Encoding {
        context_routes: assignment::ContextRoutes::configured(&[]),
        limits: temper_protocol_worker_wire::v1::CEILINGS,
        endpoints: smith_protocol_channel::Endpoints::new(entries),
        deployment: [0; 16],
        charter_bytes: 65_536,
        message_bytes: usize::MAX,
        reply_bytes: 1_048_576,
        forge_reads: temper_engine_smith::ForgeReadBounds::STOCK,
    };
    assignment::down(run.clone(), &forges, &encoding, &Values::new(0, 0), CHANNEL, Time::ZERO)
        .expect("production resolution assignment encodes");
}

/// temper/docs/design/domain/agent/README.md, 5: an unchecked push is the next brief's head.
#[test]
fn a_resolution_that_saves_and_asks_reads_its_next_pull_brief_at_the_saved_head() {
    let (mut world, requester, change, producer) = up_world(None);
    // The producer and landing branch change the same file, requiring a resolution.
    temper_engine_domain_world::kinds::produce(&mut world, change, &producer);
    let branch = row(&world, change).branch.clone();
    let landing = row(&world, change).base.clone();
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &landing, b"file", b"base moved", 1)
        .expect("base conflicts with the producer");
    let resolution = super::reviews::next_assignment(&mut world, 3);
    assert_eq!(
        row(&world, change).delegate,
        Some((
            resolution.task,
            temper_engine_domain_forge_change::Delegate::Resolve {
                base: translate::commit(world.fake.branch(b"org/repo", &landing).expect("base head")),
            }
        ))
    );
    let previous = world.fake.branch(b"org/repo", &branch).expect("producer head");
    let base = world.fake.branch(b"org/repo", &landing).expect("base head");
    let files = world.files_with(base, &[(b"file", b"resolved work in progress")]);
    let saved = fake::merge_commit(
        &mut world.fake,
        &world.fake_env.limits,
        previous,
        base,
        files,
        b"Unchecked: work in progress, saved before a question",
    )
    .expect("the worker commits the unchecked resolved tree");
    world.run_push(&resolution, &branch, saved, 2);
    let question = ask(&mut world, &resolution, change);
    let state = row(&world, change).change.state.clone();
    // A save returns the same pushed-head part as a delivery, without a checked result.
    let event = world.protocol.answer(
        CHANNEL,
        resolution.task,
        resolution.attempt,
        0,
        tasks::End::Parked,
        engine::Parts {
            copy: None,
            pushed: Box::new([forge_top::Pushed {
                tag: forge_top::tag(forge_world::REPO.forge, forge_world::REPO.repository),
                commit: translate::commit(saved),
                checked: true,
            }]),
            ..engine::Parts::none()
        },
    );
    world.send(event);
    world.until(Until::Ready);
    assert_eq!(row(&world, change).change.state, state, "a save leaves the resolution unfinished");
    answer(&mut world, &requester, change, CALL + 1);
    let resumed = super::reviews::next_assignment(&mut world, 4);
    assert_eq!(resumed.task, resolution.task, "the same resolution continues");
    assert!(resumed.attempt > resolution.attempt);
    assert!(resumed.messages.iter().any(|word| word.kind == tasks::MessageKind::Answer { question }));
    let pull = resumed
        .sections
        .iter()
        .find_map(|section| {
            if section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Pull)
                && let engine::BriefBody::Text(words) = &section.body
            {
                Some(words.as_ref())
            } else {
                None
            }
        })
        .expect("resumed resolution reads its pull section");
    let head = forge_top::commit_text(&translate::commit(saved));
    assert!(contains(pull, &head), "{}", String::from_utf8_lossy(pull));
    assert!(contains(pull, b"resolved work in progress"));
    assert_eq!(row(&world, change).change.last_head, Some(translate::commit(saved)));
    assert_eq!(live_task(&world, resolution.task).tries(), tasks::Tries::NONE);
    world.close();
}

/// temper/docs/design/domain/agent/README.md, 5: an unchecked push is the next brief's head.
#[test]
fn a_resolution_whose_save_is_not_reported_rebriefs_at_the_reread_head() {
    let (mut world, requester, change, producer) = up_world(None);
    // The producer and landing branch change the same file, requiring a resolution.
    temper_engine_domain_world::kinds::produce(&mut world, change, &producer);
    let branch = row(&world, change).branch.clone();
    let landing = row(&world, change).base.clone();
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &landing, b"file", b"base moved", 1)
        .expect("base conflicts with the producer");
    let resolution = super::reviews::next_assignment(&mut world, 3);
    assert_eq!(
        row(&world, change).delegate,
        Some((
            resolution.task,
            temper_engine_domain_forge_change::Delegate::Resolve {
                base: translate::commit(world.fake.branch(b"org/repo", &landing).expect("base head")),
            }
        ))
    );
    let previous = world.fake.branch(b"org/repo", &branch).expect("producer head");
    let base = world.fake.branch(b"org/repo", &landing).expect("base head");
    let files = world.files_with(base, &[(b"file", b"resolved work in progress")]);
    let saved = fake::merge_commit(
        &mut world.fake,
        &world.fake_env.limits,
        previous,
        base,
        files,
        b"Unchecked: work in progress, saved before a question",
    )
    .expect("the worker commits the unchecked resolved tree");
    world.run_push(&resolution, &branch, saved, 2);
    let question = ask(&mut world, &resolution, change);
    let state = row(&world, change).change.state.clone();
    let delegate = row(&world, change).delegate;
    let pull_number = row(&world, change).pull;
    let writes = world.writes.len();
    let merges = world.merges;
    // Only the authenticated read that frees this writer can report the save.
    let event = world.protocol.answer(
        CHANNEL,
        resolution.task,
        resolution.attempt,
        0,
        tasks::End::Parked,
        engine::Parts::none(),
    );
    world.send(event);
    for _ in 0..TICKS {
        world.tick();
        if super::goal_branch::writer(&world, &branch).is_none() && world.store.pending.is_empty() {
            break;
        }
    }
    assert_eq!(super::goal_branch::writer(&world, &branch), None, "the reread frees the writer");
    assert_eq!(row(&world, change).change.state, state, "a save leaves the resolution unfinished");
    assert_eq!(row(&world, change).delegate, delegate);
    assert_eq!(row(&world, change).pull, pull_number);
    assert_eq!(world.writes.len(), writes, "a save makes no forge effect");
    assert_eq!(world.merges, merges);
    answer(&mut world, &requester, change, CALL + 1);
    assert_eq!(
        row(&world, change).change.last_head,
        Some(translate::commit(saved)),
        "the accepted save pins the next brief"
    );
    let resumed = super::reviews::next_assignment(&mut world, 4);
    assert_eq!(resumed.task, resolution.task, "the same resolution continues");
    assert!(resumed.attempt > resolution.attempt);
    assert!(resumed.messages.iter().any(|word| word.kind == tasks::MessageKind::Answer { question }));
    let pull = resumed
        .sections
        .iter()
        .find_map(|section| {
            if section.kind == engine::BriefKind::Forge(engine::ForgeBriefKind::Pull)
                && let engine::BriefBody::Text(words) = &section.body
            {
                Some(words.as_ref())
            } else {
                None
            }
        })
        .expect("resumed resolution reads its pull section");
    let head = forge_top::commit_text(&translate::commit(saved));
    assert!(contains(pull, &head), "{}", String::from_utf8_lossy(pull));
    assert!(contains(pull, b"resolved work in progress"));
    assert_eq!(row(&world, change).change.last_head, Some(translate::commit(saved)));
    assert_eq!(live_task(&world, resolution.task).tries(), tasks::Tries::NONE);
    assert_eq!(row(&world, change).change.state, state);
    assert_eq!(row(&world, change).delegate, delegate);
    assert_eq!(row(&world, change).pull, pull_number);
    assert_eq!(world.writes.len(), writes);
    assert_eq!(world.merges, merges);
    world.close();
}

#[test]
fn the_change_merges_nothing_while_its_question_is_up() {
    let (mut world, _, change, producer) = up_world(None);
    ask(&mut world, &producer, change);
    let branch = row(&world, change).branch.clone();
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"file", b"agreed fix", 1)
        .expect("producer pushed");
    super::delegates::fixtures::answer_producer(&mut world, &producer);
    world.advance_ticks(TICKS);
    assert_eq!(world.merges, 0);
    assert_eq!(live_task(&world, change).questions.len(), 1);
}

#[test]
fn a_restart_keeps_an_open_question_where_it_stood() {
    let (mut world, requester, change, producer) = up_world(None);
    ask(&mut world, &producer, change);
    world.until(Until::Ready);
    // A quiescent root can still owe an API terminal. Cut only after it arrives.
    for _ in 0..TICKS {
        if world.pending.is_empty() {
            break;
        }
        world.tick();
    }
    world.until(Until::Ready);
    let questions = row(&world, change).questions.clone();
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(row(&world, change).questions, questions);
    assert_eq!(replies(&world, requester.task, change).len(), 1);
}

#[test]
fn a_coordinators_change_relays_without_a_route_in_the_call() {
    let (mut world, requester) = plan_world(None);
    let change = make_change(&mut world, &requester, CALL);
    let producer = next_producer(&mut world, change);
    ask(&mut world, &producer, change);
    assert_eq!(replies(&world, requester.task, change).len(), 1);
}

const IGNORED_QUESTIONS: &[u8] = b"Ignored questions: questions always go up.";

#[test]
fn a_changes_batch_warns_once_after_the_tasks() {
    let timing = StoryLimits { tasks_batch: Some(2), ..StoryLimits::default() };
    let (mut world, requester) = plan_world_with_limits(None, &timing, false);
    let changes = [b"First fix".as_slice(), b"Second fix"]
        .map(|words| engine::ChangeCall { questions_ignored: true, ..engine::ChangeCall::words(words.into(), None) });
    let result = world.scripted_call(&requester, CALL, engine::Tool::Change { changes: Box::new(changes) });
    let engine::CallAnswer::Delegated(tasks) = result else { panic!("change batch: {result:?}") };
    assert_eq!(tasks.len(), 2);
    assert_eq!(world.call_notices.last().expect("batch notice").as_ref(), IGNORED_QUESTIONS);
    for task in tasks {
        next_producer(&mut world, task.task);
        assert_eq!(row(&world, task.task).questions.route, Route::Up);
    }
}

pub(super) fn wait_answer(world: &mut World, producer: u64, change: u64) {
    wait_answer_with_dependency(world, producer, change, None);
}

fn wait_answer_with_dependency(world: &mut World, producer: u64, change: u64, dependency: Option<u64>) {
    let mut setup = std::collections::BTreeSet::new();
    for _ in 0..TICKS {
        world.tick();
        if let Some(dependency) = dependency {
            approve_sibling_review(world, dependency, &mut setup);
        }
        if !replies(world, producer, change).is_empty()
            && row(world, change).questions.open.is_empty()
            && world.store.pending.is_empty()
        {
            return;
        }
    }
    panic!(
        "answer relayed: merges={}; questions={:?}; waiting={:?}; changes={:?}",
        world.merges,
        row(world, change).questions,
        live_task(world, change).waiting_on,
        world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                Record::Forge { row } => match row.as_ref() {
                    forge_top::Stored::ChangeHot(row) => Some((row.task, &row.change.state)),
                    _ => None,
                },
                Record::Core(_) => None,
            })
            .collect::<Vec<_>>()
    );
}

fn bound_world() -> (World, engine::Assignment, u64, engine::Assignment, u64) {
    let (mut world, requester, change, producer) = up_world(Some(1));
    ask(&mut world, &producer, change);
    answer(&mut world, &requester, change, CALL + 1);
    wait_answer(&mut world, producer.task, change);
    let question = world.restore_delegate_question(producer.task, b"Second question: should the scope widen?");
    for _ in 0..TICKS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { why: tasks::Hold::Procedure, .. })
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    (world, requester, change, producer, question)
}

#[test]
fn past_its_bound_the_change_holds_naming_the_question() {
    let (world, requester, change, producer, question) = bound_world();
    let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } = &live_task(&world, change).phase
    else {
        panic!("held past its bound")
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("hold account") };
    let expected = format!(
        "its questions are spent: 1 of 1 taken; question {question} of task {} waits; release it to pass the question up",
        producer.task
    );
    assert_eq!(words.as_ref(), expected.as_bytes());
    assert!(matches!(
        row(&world, change).change.state,
        temper_engine_domain_forge_change::State::Held {
            hold: temper_engine_domain_forge_change::Hold {
                cause: temper_engine_domain_forge_change::Cause::Questions,
                ..
            },
            ..
        }
    ));
    assert!(replies(&world, requester.task, change).iter().any(|word| word.words.as_ref() == expected.as_bytes()));
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Taken);
}

#[test]
fn released_it_passes_the_question_up() {
    let (mut world, requester, change, _, question) = bound_world();
    let revision = live_task(&world, change).revisions.hold;
    call(&mut world, &requester, CALL + 2, engine::Tool::Release { target: change, revision, again: None });
    for _ in 0..TICKS {
        world.tick();
        if row(&world, change).questions.open.first().is_some_and(|q| q.stands == Stands::Asked) {
            break;
        }
    }
    assert_eq!(row(&world, change).questions.open[0].number, question);
    assert_eq!(
        row(&world, change).questions.open[0].stands,
        Stands::Asked,
        "answers={:?}; why={:?}; phase={:?}",
        world.answers,
        live_task(&world, change).due_reason,
        live_task(&world, change).phase
    );
    assert_eq!(row(&world, change).questions.taken, 1);
    assert!(replies(&world, requester.task, change).iter().any(|word| word.kind == tasks::MessageKind::Question
        && word.words.as_ref() == b"Second question: should the scope widen?"));
}

#[test]
fn a_question_from_another_task_names_the_enabled_route() {
    let (mut world, requester, change, _) = up_world(None);
    let before = world.answers.len();
    call(
        &mut world,
        &requester,
        CALL + 1,
        engine::Tool::Message { target: change, form: engine::MessageForm::Question, words: QUESTION.into() },
    );
    let question = world.answers[before..]
        .iter()
        .find_map(|answer| match answer {
            engine::CallAnswer::Sent { message, deferred: false, .. } => Some(*message),
            _ => None,
        })
        .expect("the call sent a question");
    for _ in 0..TICKS {
        world.tick();
        if !replies(&world, requester.task, change).is_empty() {
            break;
        }
    }
    let words = replies(&world, requester.task, change);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].kind, tasks::MessageKind::Answer { question });
    assert_eq!(
        words[0].words.as_ref(),
        b"Relays questions. Use read_task on this change; message target=this change, form=answer, question=number. Words do not answer."
    );
    assert!(row(&world, change).questions.open.is_empty());
}

#[test]
fn an_asker_that_ends_drops_its_question() {
    let (mut world, requester) = plan_world(None);
    let change = make_raw_change(&mut world, &requester, CALL, true);
    let producer = next_producer(&mut world, change);
    let number = ask(&mut world, &producer, change);
    call(
        &mut world,
        &requester,
        CALL + 1,
        engine::Tool::Cancel { target: producer.task, reason: b"stop the asker".as_slice().into() },
    );
    park_after_turn(&mut world, &producer, None, 0);
    for _ in 0..TICKS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            break;
        }
    }
    assert!(matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    assert!(world.call_errors.is_empty(), "requester may cancel its descendant: {:?}", world.call_errors);
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    assert_eq!(live_task(&world, change).questions.len(), 1, "the change still owes its own answer");
    let expected = format!(
        "Task {} ended; your answer to its question {number} goes no further: Which behavior should hold?",
        producer.task
    );
    assert!(!replies(&world, requester.task, change).iter().any(|word| word.words.as_ref() == expected.as_bytes()));
    world.restart_same();
    world.until(Until::Ready);
    answer(&mut world, &requester, change, CALL + 2);
    let revision = live_task(&world, change).revisions.hold;
    call(&mut world, &requester, CALL + 3, engine::Tool::Release { target: change, revision, again: None });
    world.advance_ticks(TICKS);
    assert!(
        row(&world, change).questions.open.is_empty(),
        "{:?}; {:?}; {:?}",
        row(&world, change).questions,
        world.answers,
        world.call_errors
    );
    assert!(live_task(&world, change).questions.is_empty());
    let words: Vec<_> = replies(&world, requester.task, change)
        .into_iter()
        .filter(|word| word.kind == tasks::MessageKind::Words && word.words.as_ref() == expected.as_bytes())
        .collect();
    assert_eq!(words.len(), 1);
    assert!(!world.store.rows.values().any(|record| matches!(record, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(line))) if line.task == producer.task && matches!(line.line, tasks::Line::Words { kind: tasks::MessageKind::Answer { .. }, .. }))));
    world.restart_same();
    world.until(Until::Ready);
    assert_eq!(
        replies(&world, requester.task, change)
            .into_iter()
            .filter(|word| word.kind == tasks::MessageKind::Words && word.words.as_ref() == expected.as_bytes())
            .count(),
        1
    );
}

#[test]
fn a_resolution_that_ends_with_a_relayed_question_still_holds_its_change() {
    let (mut world, requester, change, producer) = up_world(None);
    temper_engine_domain_world::kinds::produce(&mut world, change, &producer);
    let landing = row(&world, change).base.clone();
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &landing, b"file", b"base moved", 1)
        .expect("base conflicts with the producer");
    let resolution = super::reviews::next_assignment(&mut world, 3);
    let number = ask(&mut world, &resolution, change);
    call(
        &mut world,
        &requester,
        CALL + 1,
        engine::Tool::Cancel { target: resolution.task, reason: b"stop the asker".as_slice().into() },
    );
    park_after_turn(&mut world, &resolution, None, 0);
    for _ in 0..TICKS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { source: Some(_), .. })
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert!(
        matches!(&row(&world, change).change.state, State::Held { was, hold: temper_engine_domain_forge_change::Hold { cause: temper_engine_domain_forge_change::Cause::Failed, .. } }
        if matches!(was.as_ref(), State::Resolving { .. }))
    );
    let tasks::Phase::Held { why: tasks::Hold::Procedure, source: Some(source), .. } = &live_task(&world, change).phase
    else {
        panic!("the ended resolution holds its change with its account: {:?}", live_task(&world, change).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("resolution's account") };
    assert_eq!(
        words.as_ref(),
        format!("its resolution, task {}, was cancelled: stop the asker", resolution.task).as_bytes()
    );
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    assert_eq!(live_task(&world, change).questions.len(), 1, "the change still owes its own answer");
    assert!(matches!(live_task(&world, change).escalation,
        tasks::Escalation::Waiting { holder: tasks::EscalationHolder::Task(holder), .. } if holder == requester.task));
    world.drain_cut();
    world.restart_same();
    world.until(Until::Ready);
    answer(&mut world, &requester, change, CALL + 2);
    let revision = live_task(&world, change).revisions.hold;
    call(&mut world, &requester, CALL + 3, engine::Tool::Release { target: change, revision, again: None });
    world.advance_ticks(TICKS);
    assert!(row(&world, change).questions.open.is_empty());
    assert!(live_task(&world, change).questions.is_empty());
    let expected = format!(
        "Task {} ended; your answer to its question {number} goes no further: Which behavior should hold?",
        resolution.task
    );
    assert_eq!(
        replies(&world, requester.task, change)
            .into_iter()
            .filter(|word| word.kind == tasks::MessageKind::Words && word.words.as_ref() == expected.as_bytes())
            .count(),
        1
    );
    world.close();
}

#[test]
fn a_producers_finish_waits_for_its_requesters_answer() {
    let (mut world, requester, change, producer) = up_world(None);
    let number = ask(&mut world, &producer, change);
    super::reviews::finish_review(
        &mut world,
        &producer,
        tasks::TaskResult::Failure { reason: b"need a decision".as_slice().into() },
    );
    world.until(Until::Ready);
    assert_eq!(live_task(&world, producer.task).phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    assert_eq!(row(&world, change).delegate.map(|(task, _)| task), Some(producer.task));
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
    answer(&mut world, &requester, change, CALL + 1);
    wait_answer(&mut world, producer.task, change);
    world.until(Until::Ready);
    let resumed = next_producer(&mut world, change);
    assert_eq!(resumed.task, producer.task);
    assert!(resumed.attempt > producer.attempt);
    assert!(
        resumed
            .messages
            .iter()
            .any(|word| word.kind == tasks::MessageKind::Answer { question: number } && word.words.as_ref() == ANSWER)
    );
    finish_producing(&mut world, change, &resumed);
    assert!(row(&world, change).change.last_head.is_some(), "the resumed producer's change goes on");
    assert!(!matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }));
}

// questions.md, 1, Held for a dependency it did not start from.
#[test]
fn an_answer_with_a_new_dependency_waits_for_it_to_land() {
    let (mut world, requester) =
        plan_world_with_limits(None, &StoryLimits { tasks_batch: Some(2), ..StoryLimits::default() }, false);
    let change = make_raw_change(&mut world, &requester, CALL, true);
    let producer = next_producer(&mut world, change);
    world.until(Until::Ready);
    ask(&mut world, &producer, change);
    park_after_turn(&mut world, &producer, None, 0);
    let dependency = make_raw_change(&mut world, &requester, CALL + 1, false);
    let upstream = next_producer(&mut world, dependency);
    let mut amendment =
        temper_engine_domain_world::fixtures::task_amendment(None, None, b"Land the prerequisite first");
    amendment.dependencies = Some(Box::new([dependency]));
    let revision = live_task(&world, change).revisions.spec;
    call(
        &mut world,
        &requester,
        CALL + 2,
        engine::Tool::Amend { keep_parameters: false, target: change, revision, amendment },
    );
    answer(&mut world, &requester, change, CALL + 3);
    for _ in 0..TICKS {
        world.tick();
        if row(&world, change).questions.open.first().is_some_and(|q| matches!(q.stands, Stands::Held { .. })) {
            break;
        }
    }
    assert!(matches!(&row(&world, change).questions.open[0].stands,
        Stands::Held { answer, blocked: Some(Blocked { dependency: Some(blocker), .. }), .. }
        if answer.as_ref() == ANSWER && *blocker == dependency));
    assert_eq!(replies(&world, producer.task, change).len(), 0);
    let branch = row(&world, dependency).branch.clone();
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"prerequisite", b"ready", 1)
        .expect("prerequisite pushed");
    super::delegates::fixtures::answer_producer(&mut world, &upstream);
    wait_answer_with_dependency(&mut world, producer.task, change, Some(dependency));
    assert_eq!(world.merges, 1);
    assert_eq!(replies(&world, producer.task, change)[0].words.as_ref(), ANSWER);
}

pub(crate) struct AddedDependency {
    pub(crate) world: World,
    pub(crate) requester: engine::Assignment,
    pub(crate) dependency: u64,
    pub(crate) change: u64,
    upstream: engine::Assignment,
    pub(crate) producer: engine::Assignment,
    pub(crate) question: u64,
    pub(crate) relay_number: u64,
}

pub(crate) fn existing_sibling_question() -> AddedDependency {
    // The held answer and its delivered notice share ordinary step room.
    let limits = StoryLimits { tasks_batch: Some(2), ..StoryLimits::default() };
    let (mut world, requester) = plan_world_with_limits(None, &limits, false);
    let dependency = make_change(&mut world, &requester, CALL);
    let upstream = next_producer(&mut world, dependency);
    let change = make_change(&mut world, &requester, CALL + 1);
    let producer = next_producer(&mut world, change);
    let question = ask(&mut world, &producer, change);
    park_after_turn(&mut world, &producer, None, 0);
    let mut amendment =
        temper_engine_domain_world::fixtures::task_amendment(None, None, b"Land the existing sibling first");
    amendment.dependencies = Some(Box::new([dependency]));
    let revision = live_task(&world, change).revisions.spec;
    call(
        &mut world,
        &requester,
        CALL + 2,
        engine::Tool::Amend { keep_parameters: false, target: change, revision, amendment },
    );
    assert_eq!(live_task(&world, change).started_from(), NO_STARTED_FROM);
    let relay_number = live_task(&world, change).questions[0].number;
    answer(&mut world, &requester, change, CALL + 3);
    let mut story =
        AddedDependency { world, requester, dependency, change, upstream, producer, question, relay_number };
    assert_answer_held(&mut story);
    story
}

pub(crate) fn held_since(story: &AddedDependency) -> skein_lib::Wall {
    let change = row(&story.world, story.change);
    let Stands::Held { answer, question, blocked: Some(Blocked { dependency, since }) } =
        &change.questions.open[0].stands
    else {
        panic!("answer held by the dependency: {:?}", change.questions.open)
    };
    assert_eq!(answer.as_ref(), ANSWER);
    assert_eq!(*question, story.relay_number);
    assert_eq!(*dependency, Some(story.dependency));
    *since
}

fn assert_answer_held(story: &mut AddedDependency) {
    story.world.advance_ticks(TICKS);
    let since = held_since(story);
    let words = format!(
        "Your answer to question {} is held until task {} ends; held since {}.",
        story.relay_number,
        story.dependency,
        std::str::from_utf8(&since.utc_second()).expect("the UTC second is ASCII")
    );
    let notices: Vec<_> = replies(&story.world, story.requester.task, story.change)
        .into_iter()
        .filter(|word| word.kind == tasks::MessageKind::Words && word.words.starts_with(b"Your answer to question "))
        .collect();
    assert_eq!(notices.len(), 1, "one held notice before delivery");
    assert_eq!(notices[0].words.as_ref(), words.as_bytes());
    assert_eq!(notices[0].at, since);
    assert_eq!(replies(&story.world, story.producer.task, story.change).len(), 0);
    assert!(
        !story.world.assigned.iter().any(|run| run.task == story.producer.task && run.attempt > story.producer.attempt)
    );
    assert_pending_dependency(&story.world, story.change, story.dependency);
}

pub(crate) fn land_sibling_and_resume(story: &mut AddedDependency) {
    let resumed = resume_after_sibling_lands(story);
    finish_producing(&mut story.world, story.change, &resumed);
    both_land(&mut story.world, story.change, story.dependency);
}

pub(crate) fn resume_after_sibling_lands(story: &mut AddedDependency) -> engine::Assignment {
    let since = held_since(story);
    let AddedDependency { world, dependency, change, requester, upstream, producer, question, relay_number } = story;
    let branch = row(world, *dependency).branch.clone();
    world.external(2, raw::Op::Git(raw::Git::Create { branch: branch.clone(), commit: world.main_tip() }));
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", &branch, b"prerequisite", b"ready", 1)
        .expect("sibling pushed");
    super::goal_landing::status(world, head, raw::Check::Passed);
    super::delegates::fixtures::answer_producer(world, upstream);
    let resumed = wait_for_answered_producer(world, *change, producer, *question, Some(*dependency));
    let delivered = format!(
        "Your answer to question {relay_number}, held since {}, is delivered to task {}.",
        std::str::from_utf8(&since.utc_second()).expect("the UTC second is ASCII"),
        producer.task
    );
    let notices: Vec<_> = replies(world, requester.task, *change)
        .into_iter()
        .filter(|word| word.kind == tasks::MessageKind::Words && word.words.as_ref() == delivered.as_bytes())
        .collect();
    assert_eq!(notices.len(), 1, "one delivery notice comes with the answer");
    let answer = resumed
        .messages
        .iter()
        .find(|word| word.kind == (tasks::MessageKind::Answer { question: *question }))
        .expect("the resumed producer receives the answer");
    assert_eq!(notices[0].at, answer.at);
    let State::Landed { merge, .. } = row(world, *dependency).change.state else { panic!("sibling landed") };
    let landing = row(world, *change).base.clone();
    let tip = super::goal_branch::branch_tip(world, &landing);
    assert_eq!(translate::commit(tip), merge);
    assert_eq!(world.merges, 1);
    let repository = resumed
        .workspace
        .repositories
        .iter()
        .find(|item| item.provider == forge_world::REPO)
        .expect("resumed repository");
    // Nothing was pushed or saved: the next attempt starts from the landing branch itself.
    assert_eq!(repository.start, engine::ForgeStart::Base(landing));
    resumed
}

// draft/archive/producer-reach.md, 5, story 1; questions.md, 1, Held for a dependency it did not start from.
#[test]
fn an_answer_waits_for_an_existing_sibling_and_resumes_at_its_landed_tip() {
    let mut story = existing_sibling_question();
    land_sibling_and_resume(&mut story);
}

#[test]
fn a_restart_keeps_an_answer_held_until_its_added_dependency_lands() {
    let mut story = existing_sibling_question();
    let since = held_since(&story);
    story.world.restart_same();
    assert_answer_held(&mut story);
    assert_eq!(held_since(&story), since);
    land_sibling_and_resume(&mut story);
}

// questions.md, 1: a change into another repository orders landings, not answers.
#[test]
fn a_pending_change_into_another_repository_does_not_hold_an_answer() {
    let (mut world, requester) = plan_world_with(None, true);
    let dependency = make_change(&mut world, &requester, CALL);
    next_producer(&mut world, dependency);
    world.adopted.clear();
    world.send(engine::Event::Party(engine::PartyInput::Application {
        scope: people::ApplicationScope::Project(1),
        reply_to: ReplyTo::new(Token::new(94)),
        sign_in: world.signed_in.expect("owner session"),
        key: [94; 16],
        digest: [6; 32],
        carried: None,
        request: engine::Application::Forge(forge_top::Ask::Adopt(forge_top::Adoption {
            project: 1,
            home: false,
            forge: forge_world::REPO.forge,
            host: b"forge.example".as_slice().into(),
            owner: b"org".as_slice().into(),
            name: b"lib".as_slice().into(),
            prefix: b"temper/".as_slice().into(),
            role: forge_top::Role::Owned,
            landing: b"main".as_slice().into(),
            ci: true,
            checks: Box::new([]),
        })),
    }));
    world.until(Until::Adopted);
    assert!(
        matches!(world.adopted.as_slice(), [forge_top::ApplicationOutcome::Adopted(_)]),
        "library adopted: {:?}",
        world.adopted
    );
    let mut spec = engine::ChangeCall::words(b"Change lib".as_slice().into(), Some(b"org/lib".as_slice().into()));
    spec.after = Box::new([engine::ChangeAfter::Task(dependency)]);
    call(&mut world, &requester, CALL + 1, engine::Tool::Change { changes: Box::new([spec]) });
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else { panic!("dependent made") };
    let change = made[0].task;
    let producer = next_producer(&mut world, change);
    assert_ne!(row(&world, dependency).repository, row(&world, change).repository);
    assert_eq!(live_task(&world, change).started_from(), NO_STARTED_FROM);
    let question = ask(&mut world, &producer, change);
    park_after_turn(&mut world, &producer, None, 0);
    answer(&mut world, &requester, change, CALL + 2);
    resumed_producer(&mut world, change, &producer, question);
    assert_pending_dependency(&world, change, dependency);
}

fn assert_pending_dependency(world: &World, change: u64, dependency: u64) {
    assert_eq!(live_task(world, change).waiting_on.as_ref(), &[dependency]);
    assert!(test_access::core(world.root.test_engine()).tasks.task(dependency).is_some());
    assert!(!matches!(live_task(world, dependency).phase, tasks::Phase::Ended(_) | tasks::Phase::Closing(_)));
    assert_eq!(world.merges, 0);
}

fn resumed_producer(
    world: &mut World,
    change: u64,
    producer: &engine::Assignment,
    question: u64,
) -> engine::Assignment {
    wait_for_answered_producer(world, change, producer, question, None)
}

fn wait_for_answered_producer(
    world: &mut World,
    change: u64,
    producer: &engine::Assignment,
    question: u64,
    sibling: Option<u64>,
) -> engine::Assignment {
    let mut setup = std::collections::BTreeSet::new();
    for _ in 0..TICKS {
        world.tick();
        if let Some(sibling) = sibling {
            approve_sibling_review(world, sibling, &mut setup);
        }
        if let Some(run) = world.assigned.iter().find(|run| run.task == producer.task && run.attempt > producer.attempt)
        {
            assert!(
                run.messages
                    .iter()
                    .any(|word| word.kind == tasks::MessageKind::Answer { question } && word.words.as_ref() == ANSWER)
            );
            assert!(row(world, change).questions.open.is_empty());
            return run.clone();
        }
    }
    panic!(
        "the producer starts its next attempt after the answer; sibling: {:?}",
        sibling.map(|sibling| row(world, sibling).change.state)
    );
}

fn approve_sibling_review(world: &mut World, change: u64, sent: &mut std::collections::BTreeSet<u64>) {
    let Some((reviewer, temper_engine_domain_forge_change::Delegate::Gate { .. })) = row(world, change).delegate else {
        return;
    };
    if let Some(run) = world.assigned.iter().find(|run| run.task == reviewer).cloned()
        && sent.insert(reviewer)
    {
        super::reviews::finish_review(
            world,
            &run,
            tasks::TaskResult::Verdict {
                raised: Box::new([]),
                code: 1,
                fields: Box::new([]),
                words: b"Approved for landing.".as_slice().into(),
            },
        );
    }
}

fn both_land(world: &mut World, change: u64, dependency: u64) {
    let mut setup = std::collections::BTreeSet::new();
    for _ in 0..LAND_TICKS {
        world.tick();
        approve_sibling_review(world, dependency, &mut setup);
        approve_sibling_review(world, change, &mut setup);
        if matches!(row(world, change).change.state, State::Landed { .. }) {
            break;
        }
    }
    assert!(matches!(row(world, dependency).change.state, State::Landed { .. }), "{:?}", row(world, dependency));
    assert!(matches!(row(world, change).change.state, State::Landed { .. }), "{:?}", row(world, change));
    assert_eq!(world.merges, 2);
}

struct EarlyQuestion {
    world: World,
    requester: engine::Assignment,
    dependency: u64,
    change: u64,
    upstream: engine::Assignment,
    producer: engine::Assignment,
    head: u64,
    question: u64,
}

fn early_question() -> EarlyQuestion {
    let (mut world, requester) = plan_world(None);
    let dependency = make_change(&mut world, &requester, CALL);
    let upstream = next_producer(&mut world, dependency);
    let base = world.main_tip();
    let (head, upstream) = super::early_start::checked_push(&mut world, &upstream, base, b"prerequisite");
    let mut spec = engine::ChangeCall::words(b"Use the prerequisite".as_slice().into(), None);
    spec.after = Box::new([engine::ChangeAfter::Task(dependency)]);
    call(&mut world, &requester, CALL + 1, engine::Tool::Change { changes: Box::new([spec]) });
    let Some(engine::CallAnswer::Delegated(made)) = world.answers.last() else { panic!("dependent made") };
    let change = made[0].task;
    let producer = next_producer(&mut world, change);
    assert_eq!(
        producer.workspace.repositories[0].start,
        engine::ForgeStart::Merged {
            branch: row(&world, change).base.clone(),
            heads: Box::new([translate::commit(head)])
        }
    );
    assert_pending_dependency(&world, change, dependency);
    let question = ask(&mut world, &producer, change);
    park_after_turn(&mut world, &producer, None, 0);
    world.until(Until::Ready);
    EarlyQuestion { world, requester, dependency, change, upstream, producer, head, question }
}

fn finish_early_pair(
    world: &mut World,
    change: u64,
    dependency: u64,
    producer: &engine::Assignment,
    upstream: &engine::Assignment,
    head: u64,
) {
    super::early_start::push(world, producer, head, b"dependent");
    super::delegates::fixtures::answer_producer(world, producer);
    world.advance_ticks(TICKS);
    assert_pending_dependency(world, change, dependency);
    super::delegates::fixtures::answer_producer(world, upstream);
    both_land(world, change, dependency);
}

#[test]
fn an_early_producers_answer_arrives_while_its_dependency_is_pending() {
    let EarlyQuestion { mut world, requester, dependency, change, upstream, producer, head, question } =
        early_question();
    let activity = live_task(&world, producer.task).last_activity;
    let attempts = world.assigned.iter().filter(|run| run.task == producer.task).count();
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task: producer.task,
                    words: b"Please continue".as_slice().into(),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            );
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(99)),
                    sign_in: world.signed_in.expect("owner session"),
                    key: [99; 16],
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
    world.advance_ticks(TICKS);
    assert!(live_task(&world, producer.task).last_activity > activity);
    assert_eq!(world.assigned.iter().filter(|run| run.task == producer.task).count(), attempts);
    assert_eq!(live_task(&world, producer.task).questions[0].number, question);
    answer(&mut world, &requester, change, CALL + 2);
    wait_answer(&mut world, producer.task, change);
    let resumed = resumed_producer(&mut world, change, &producer, question);
    assert_pending_dependency(&world, change, dependency);
    finish_early_pair(&mut world, change, dependency, &resumed, &upstream, head);
}

#[test]
fn a_restart_relays_a_held_answer_while_its_dependency_is_pending() {
    let EarlyQuestion { mut world, requester: _, dependency, change, upstream, producer, head, question } =
        early_question();
    world.drain_cut();
    // A committed answer left held by an earlier build: jig has spent the change's question credit.
    let mut saved = row(&world, change).clone();
    saved.questions.open[0].stands = Stands::Held { answer: ANSWER.into(), question: 0, blocked: None };
    let mut task = Box::new(live_task(&world, change).clone());
    task.questions = Box::new([]);
    world.store.seed(
        Box::new([
            Record::Forge { row: Box::new(forge_top::Stored::Change(Box::new(saved))) },
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task))),
        ]),
        Box::new([]),
    );
    world.restart_same();
    wait_answer(&mut world, producer.task, change);
    let resumed = resumed_producer(&mut world, change, &producer, question);
    assert_pending_dependency(&world, change, dependency);
    finish_early_pair(&mut world, change, dependency, &resumed, &upstream, head);
}

#[test]
fn a_change_sends_batch_one_feedback_once_after_a_restart() {
    let (mut world, requester, change, producer) = up_world(None);
    assert_eq!(world.env.limits.tasks.batch, 1);
    world.drain_cut();
    let mut task = Box::new(live_task(&world, change).clone());
    let mut header = world.store.header();
    let mut inbox = task.inbox.into_vec();
    // At the restored cut, the report's reply spends the only message slot.
    // The other input models an old inbox answer: jig would refuse it at admission today.
    for (from, kind) in
        [(producer.task, tasks::MessageKind::Words), (requester.task, tasks::MessageKind::Answer { question: 1 })]
    {
        header.messages += 1;
        inbox.push(tasks::Word {
            forced: false,
            number: header.messages,
            from: tasks::Party::Task(from),
            kind,
            words: ANSWER.into(),
            at: world.env.wall,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        });
    }
    task.inbox = inbox.into_boxed_slice();
    task.last_message = header.messages;
    task.phase = tasks::Phase::Active(tasks::Active::Due);
    world.store.seed(
        Box::new([
            Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task))),
            Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
        ]),
        Box::new([]),
    );
    world.restart_same();
    for _ in 0..TICKS {
        world.tick();
        if !row(&world, change).questions.replies.is_empty() && world.store.pending.is_empty() {
            break;
        }
    }
    let expected =
        format!("Task {change} has no question open to you; read_task on task {change} shows its questions.");
    let saved = row(&world, change).questions.replies;
    assert_eq!(saved.len(), 1, "the second reply is saved before it is sent");
    assert_eq!(saved[0].target, requester.task);
    assert_eq!(saved[0].question, None);
    assert_eq!(saved[0].words.as_ref(), expected.as_bytes());
    assert_eq!(replies(&world, producer.task, change)[0].words.as_ref(), REPORT_IN_FINISH);
    assert_eq!(replies(&world, requester.task, change), [] as [&tasks::Word; 0]);
    // Keep the saved reply, but lose any live forge calls at this cut.
    world.crash_restart(world.store.header().commits);
    world.advance_ticks(TICKS);
    let replies = replies(&world, requester.task, change);
    assert_eq!(replies.len(), 1, "the saved reply is sent exactly once");
    assert_eq!(replies[0].kind, tasks::MessageKind::Words);
    assert_eq!(replies[0].words.as_ref(), expected.as_bytes());
    assert!(row(&world, change).questions.replies.is_empty());
}

#[test]
fn a_batch_of_one_answers_then_asks_the_next_question() {
    let (mut world, requester, change, producer) = up_world(None);
    let first = ask(&mut world, &producer, change);
    let second = world.restore_delegate_question(producer.task, b"Another question, kept whole.");
    for _ in 0..TICKS {
        world.tick();
        if row(&world, change).questions.open.len() == 2 && world.store.pending.is_empty() {
            break;
        }
    }
    answer(&mut world, &requester, change, CALL + 1);
    for _ in 0..TICKS {
        world.tick();
        if row(&world, change).questions.open.len() == 1
            && row(&world, change).questions.open[0].stands == Stands::Asked
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert_eq!(world.env.limits.tasks.batch, 1);
    assert_eq!(row(&world, change).questions.open[0].number, second);
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    assert_eq!(row(&world, change).questions.taken, 2);
    assert_eq!(replies(&world, producer.task, change)[0].kind, tasks::MessageKind::Answer { question: first });
    assert_eq!(
        replies(&world, requester.task, change).iter().filter(|word| word.kind == tasks::MessageKind::Question).count(),
        2
    );
}

pub(super) fn fill_requester_inbox(world: &mut World, requester: &engine::Assignment) -> u32 {
    let mut target = Box::new(live_task(world, requester.task).clone());
    let mut header = world.store.header();
    // The change's terminal keeps one inbox slot; fill the ordinary slots.
    let ordinary = world.env.limits.tasks.inbox_messages
        - u32::try_from(target.delegates.len()).expect("the live delegates fit u32");
    let mut inbox = target.inbox.into_vec();
    for _ in 0..ordinary {
        header.messages += 1;
        inbox.push(tasks::Word {
            forced: false,
            number: header.messages,
            from: target.requester,
            kind: tasks::MessageKind::Words,
            words: b"Pending instruction".as_slice().into(),
            at: world.env.wall,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        });
    }
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(mut proof)))) = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(requester.task))))
        .cloned()
    else {
        panic!("requester run proof")
    };
    let offered: Vec<u64> = inbox
        .iter()
        .take(usize::try_from(world.env.limits.tasks.run_inbox).expect("run inbox bound"))
        .map(|word| word.number)
        .collect();
    proof.offered = offered.last().copied();
    proof.outstanding = offered.into_boxed_slice();
    target.inbox = inbox.into_boxed_slice();
    target.last_message = header.messages;
    header.commits += 1;
    world.store.pending.push_back((
        header.commits,
        Box::new([
            engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(target)))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(
                proof,
            )))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
                header,
            )))),
        ]),
    ));
    world.store.apply();
    world.restart_same();
    ordinary
}

#[test]
fn a_full_requester_inbox_holds_the_question_for_release() {
    let (mut world, requester, change, producer) = up_world(None);
    world.restore_delegate_question(producer.task, QUESTION);
    let ordinary = fill_requester_inbox(&mut world, &requester);
    for _ in 0..TICKS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { why: tasks::Hold::EffectFailed, .. })
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } =
        &live_task(&world, change).phase
    else {
        panic!("question refusal holds: {:?}", live_task(&world, change).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("jig's refusal account") };
    assert!(words.windows(b"busy: its inbox is full".len()).any(|part| part == b"busy: its inbox is full"));
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Taken);
    assert_eq!(row(&world, change).questions.open[0].words.as_ref(), QUESTION);
    assert!(live_task(&world, change).questions.is_empty());
    let turn = live_task(&world, requester.task).turn() + 1;
    let Some(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::RunProof(proof)))) = world
        .store
        .rows
        .get(&Key::Core(jig_domain_core::Key::Core(jig_domain_core::CoreKey::RunProof(requester.task))))
    else {
        panic!("requester proof")
    };
    let read = proof.offered.expect("the full inbox's offered prefix");
    world.send(protocol::turn(
        CHANNEL,
        requester.task,
        requester.attempt,
        turn,
        0,
        Some(read),
        b"Read the pending instructions",
    ));
    for _ in 0..TICKS {
        world.tick();
        if live_task(&world, requester.task).inbox.len() < usize::try_from(ordinary).expect("ordinary inbox bound")
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    let revision = live_task(&world, change).revisions.hold;
    call(&mut world, &requester, CALL + 1, engine::Tool::Release { target: change, revision, again: None });
    for _ in 0..TICKS {
        world.tick();
        if row(&world, change).questions.open[0].stands == Stands::Asked && world.store.pending.is_empty() {
            break;
        }
    }
    assert_eq!(
        row(&world, change).questions.open[0].stands,
        Stands::Asked,
        "answers={:?}; requester inbox={}; requester turn={}; change phase={:?}; change state={:?}",
        world.answers,
        live_task(&world, requester.task).inbox.len(),
        live_task(&world, requester.task).turn(),
        live_task(&world, change).phase,
        row(&world, change).change.state
    );
    assert_eq!(
        row(&world, change).delegate,
        Some((producer.task, temper_engine_domain_forge_change::Delegate::Produce))
    );
    assert_eq!(
        world.assigned.iter().filter(|run| live_task(&world, run.task).requester == tasks::Party::Task(change)).count(),
        1
    );
    answer(&mut world, &requester, change, CALL + 2);
    wait_answer(&mut world, producer.task, change);
}

#[test]
fn a_retried_step_relays_the_question_once() {
    let (mut world, requester, change, producer) = up_world(None);
    world.restore_delegate_question(producer.task, QUESTION);
    let mut cut = false;
    for _ in 0..TICKS {
        if world.tick_losing_reply_commit(requester.task) {
            cut = true;
            break;
        }
    }
    assert!(cut, "lose the acknowledgement of the atomic relay step");
    world.restart_same();
    world.advance_ticks(TICKS);
    assert_eq!(row(&world, change).questions.open.len(), 1);
    assert_eq!(row(&world, change).questions.open[0].stands, Stands::Asked);
    let words = replies(&world, requester.task, change);
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].kind, tasks::MessageKind::Question);
    assert_eq!(words[0].words.as_ref(), QUESTION);
}
