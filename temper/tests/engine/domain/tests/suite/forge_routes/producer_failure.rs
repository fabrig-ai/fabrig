//! Explicit no-change completion and production failures in the engine domain world.
use super::questions::row as change_row;
use super::*;
use jig_domain_core::reads;
use jig_domain_link::EndpointBound;
use temper_engine_domain_forge_change::{Cause, State};
use temper_engine_domain_world::{
    forge_routes::{ChangeOwner, change_method, host_change_owner, start_change_owner},
    starting,
};

const CHANNEL: Token = Token::new(7);
const STEPS: u32 = 200;
const REASON: &[u8] = b"the repository has no search UI: it is a table-printing command-line program; no files changed";

pub(super) fn failed_production(reason: &[u8]) -> (World, engine::Assignment, u64) {
    production(tasks::TaskResult::Failure { reason: reason.into() })
}

fn production(result: tasks::TaskResult) -> (World, engine::Assignment, u64) {
    let world = World::configured_limits(
        true,
        true,
        false,
        1000,
        Gate::default(),
        None,
        StoryLimits { result_bytes: Some(tasks::HOLD_ACCOUNT_BYTES), ..StoryLimits::default() },
    );
    let mut world = change_method(world, ChangeOwner::Untracked, false, tasks::HOLD_ACCOUNT_BYTES);
    host_change_owner(&mut world);
    let owner = start_change_owner(
        &mut world,
        92,
        b"Fix widget's empty search state",
        tasks::TemplateBudget::AsAllowed { cap: Some(200) },
    );
    let answer = super::change_tool::change(&mut world, &owner, 93, None, b"Fix widget's empty search state");
    let engine::CallAnswer::Delegated(made) = answer else { panic!("change delegated: {answer:?}") };
    let producer = super::reviews::next_assignment(&mut world, 1);
    let event = world.protocol.answer(CHANNEL, owner.task, owner.attempt, 1, tasks::End::Parked, engine::Parts::none());
    world.send(event);
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished { result, cancel_delegates: false },
        engine::Parts::none(),
    );
    world.send(event);
    let change = made[0].task;
    for _ in 0..STEPS {
        world.tick();
        if world.store.rows.contains_key(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(change))))
            || matches!(live_task(&world, change).phase, tasks::Phase::Held { .. })
        {
            return (world, owner, change);
        }
    }
    panic!("production did not settle its change");
}

fn assert_no_change(world: &World, change: u64) {
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(change)));
    let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key)
    else {
        panic!("no-change task ended")
    };
    assert!(matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::NoChange { words , .. }))
        if words.as_ref() == REASON));
    assert!(!world.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))
        if matches!(task.escalation, tasks::Escalation::Waiting { .. }))));
    let Some(row) = world.store.change(change) else { panic!("durable change") };
    assert!(row.pull.is_none());
    assert_eq!(world.merges, 0);
}

fn stock_search_chat() -> (World, engine::Assignment) {
    let model = stock::box_model();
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

        providers: Box::default(),
        endpoints: Box::default(),
    };
    let limits = temper_engine_domain_world::forge_routes::box_limits();
    let defaults = temper_engine_service_stock::stock::with_models(llm.models.clone(), limits.tasks.result_bytes);
    let world = World::configured_stock_limits(&defaults, &model, &limits);
    let mut world = starting::adopted(world);
    let mut event = protocol::hello_slots(CHANNEL, 2, Box::default());
    let engine::Event::Worker(engine::WorkerInput::Link { link: engine::Link::Hello { hello, .. }, .. }) = &mut event
    else {
        panic!("scripted worker hello")
    };
    hello.bounds.turns = 800;
    hello.bounds.time = Duration::from_secs(28_800);
    hello.bounds.spend = defaults.rules.maximum_run_spend;
    hello.bounds.endpoints =
        Box::new([EndpointBound { endpoint: model.endpoint, window: model.window, output: model.output }]);
    hello.bounds.message_bytes = world.env.limits.tasks.result_bytes.max(world.env.limits.tasks.message_bytes);
    hello.bounds.inbox = world.env.limits.tasks.run_inbox;
    world.send(event);
    let request = engine::StartChat {
        project: 1,
        words: b"Fix widget's empty search state".as_slice().into(),
        budget: None,
        deadline: None,
        llm: None,
        after: Box::new([]),
    };
    let (task, _, _) = starting::started(starting::begin_chat(&mut world, 92, request), b"chat");
    let chat = starting::assigned(&mut world, task);
    assert_eq!(chat.charter, 17);
    (world, chat)
}

fn read_search_code(world: &mut World, chat: &engine::Assignment) {
    const CODE: &[u8] = b"fn main() { println!(\"name count\"); }\n";
    let head = fake::advance(&mut world.fake, &world.fake_env, b"org/repo", b"main", b"src/main.rs", CODE, 1)
        .expect("table printer");
    let branch = super::change_tool::named_read(world, chat, 93, b"read_branch", br#"{"branch":"main"}"#);
    let digits = engine::commit_text(&translate::commit(head));
    let rendered = temper_engine_smith::answer(&branch);
    assert!(!rendered.error(), "{branch:?}");
    assert!(rendered.text().windows(digits.len()).any(|part| part == digits.as_ref()));
    let input = format!(r#"{{"head":"{}","path":"src/main.rs"}}"#, core::str::from_utf8(&digits).expect("head"));
    let file = super::change_tool::named_read(world, chat, 94, b"read_file", input.as_bytes());
    let rendered = temper_engine_smith::answer(&file);
    assert!(!rendered.error(), "{file:?}");
    assert!(rendered.text().windows(CODE.len()).any(|part| part == CODE));
}

fn person_reply(world: &mut World, chat: &engine::Assignment, reply: &[u8]) {
    let read = chat.messages.iter().map(|word| word.number).max();
    world.send(protocol::turn(CHANNEL, chat.task, chat.attempt, 1, 0, read, reply));
    park_after_turn(world, chat, read, 1);
    world.advance_ticks(STEPS);
    let reads::Answer::Ended(past) =
        world.party_read(reads::Read::Turn { task: chat.task, attempt: chat.attempt, turn: 1 })
    else {
        panic!("person reads the chat's reply")
    };
    let reads::EndedValue::Turn(turn) = past.value else { panic!("chat turn") };
    assert_eq!(turn.transcript.as_ref(), reply);
}

#[test]
fn a_stock_chat_reports_its_delegates_no_change_conclusion() {
    let (mut world, chat) = stock_search_chat();
    read_search_code(&mut world, &chat);
    let offer = super::work::offer_for_test(
        &mut world,
        &chat,
        b"change",
        b"Fix widget's empty search state. The code prints a table; it has no search implementation.",
    );
    let answer = starting::application(
        &mut world,
        95,
        95,
        engine::Application::AcceptOffer(forge_top::AcceptOffer {
            project: 1,
            task: chat.task,
            offer,
            budget: forge_top::OpenBudget::AsAllowed,
        }),
    );
    let engine::ApplicationAnswer::Adopt(forge_top::ApplicationOutcome::OfferStarted { task: change, .. }) = answer
    else {
        panic!("accepted change: {answer:?}")
    };
    let producer = super::questions::next_producer(&mut world, change);
    // Delivery parks the chat with the offer, rather than claiming that a tool started work.
    let reads::Answer::Ended(past) =
        world.party_read(reads::Read::Turn { task: chat.task, attempt: chat.attempt, turn: 1 })
    else {
        panic!("person reads the offer's reply");
    };
    let reads::EndedValue::Turn(turn) = past.value else { panic!("chat turn") };
    assert_eq!(turn.transcript.as_ref(), b"Here is the work");
    let assigned = world.assigned.len();
    let event = world.protocol.answer(
        CHANNEL,
        producer.task,
        producer.attempt,
        5,
        tasks::End::Finished {
            result: tasks::TaskResult::NoChange { raised: Box::new([]), words: REASON.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    world.send(event);
    let resumed = super::reviews::next_assignment(&mut world, assigned);
    assert_eq!(resumed.task, chat.task);
    assert!(resumed.attempt > chat.attempt);
    assert_no_change(&world, change);
    let notice = resumed
        .messages
        .iter()
        .find(|word| {
            word.from == tasks::Party::Task(change)
                && word.kind == tasks::MessageKind::Result(tasks::ResultKind::NoChange { raised: Box::new([]) })
        })
        .expect("successful no-change conclusion wakes the chat");
    assert_eq!(notice.words.as_ref(), REASON);
    let instructions = core::str::from_utf8(&resumed.run.policy.instructions).expect("stock instructions");
    assert!(instructions.contains("You start nothing yourself."));
    // The scripted worker relays the delivered conclusion under the assigned stock instructions.
    let reply = format!("Nothing changed: {}", core::str::from_utf8(&notice.words).expect("conclusion"));
    person_reply(&mut world, &resumed, reply.as_bytes());
    assert_eq!(world.assigned.len(), assigned + 1, "the chat parks after consuming its result");
    assert!(matches!(live_task(&world, chat.task).phase, tasks::Phase::Active(tasks::Active::Idle)));
    world.close();
}

fn account(world: &World, change: u64) -> &[u8] {
    let tasks::Phase::Held { why: tasks::Hold::EffectFailed, source: Some(source), .. } =
        &live_task(world, change).phase
    else {
        panic!("retained failure hold: {:?}", live_task(world, change).phase)
    };
    let tasks::HoldSource::Account { words, .. } = source.as_ref() else { panic!("producer's account") };
    words
}

#[test]
fn a_producer_failure_uses_the_hold_account_bound_even_with_a_smaller_message_bound() {
    let bound = usize::try_from(tasks::HOLD_ACCOUNT_BYTES).expect("hold bound");
    let mut reason = vec![b'x'; bound];
    reason[..REASON.len()].copy_from_slice(REASON);
    let (world, chat, change) = failed_production(&reason);
    assert_eq!(world.env.limits.tasks.message_bytes, 128);
    assert_eq!(account(&world, change), reason, "a whole hold account is never cut to the inbox bound");
    let notice = live_task(&world, chat.task)
        .inbox
        .iter()
        .find(|word| word.from == tasks::Party::Task(change) && word.kind == tasks::MessageKind::Words)
        .expect("requester notified");
    assert_eq!(notice.words.len(), usize::try_from(world.env.limits.tasks.message_bytes).expect("message bound"));
    assert!(notice.words.starts_with(REASON));
    assert!(notice.words.ends_with(b"..."));
}

#[test]
fn a_refused_failure_notice_still_holds_and_escalates_the_change() {
    let (mut world, requester) = super::questions::plan_world(None);
    let change = super::questions::make_change(&mut world, &requester, 93);
    let producer = super::questions::next_producer(&mut world, change);
    world.drain_cut();
    super::questions::fill_requester_inbox(&mut world, &requester);
    world.until(Until::Ready);
    super::reviews::finish_review(&mut world, &producer, tasks::TaskResult::Failure { reason: REASON.into() });
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, change).escalation, tasks::Escalation::Waiting { .. })
            && world.store.pending.is_empty()
        {
            break;
        }
    }
    assert_eq!(account(&world, change), REASON);
    assert!(matches!(
        change_row(&world, change).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Failed, .. }, .. }
    ));
    assert!(
        std::iter::from_fn(|| world.root.pop_fact())
            .any(|fact| matches!(fact, engine::Fact::StepRefused { task, .. } if task == change)),
        "the failure notice's step was refused whole"
    );
    assert!(!live_task(&world, requester.task).inbox.iter().any(|word| word.from == tasks::Party::Task(change)
        && word.kind == tasks::MessageKind::Words
        && word.words.as_ref() == REASON));
    let tasks::Escalation::Waiting { holder, entry, .. } = live_task(&world, change).escalation else {
        panic!("the refused notice cannot lose the escalation")
    };
    assert_eq!(holder, tasks::EscalationHolder::Task(requester.task));
    // The holder's run must read its full offered prefix before more can be delivered.
    world.scripted_read_inbox(&requester);
    for _ in 0..STEPS {
        world.tick();
        if world
            .delivered_messages
            .get(&(requester.task, requester.attempt))
            .is_some_and(|words| words.contains(&entry))
        {
            break;
        }
    }
    assert!(
        world.delivered_messages.get(&(requester.task, requester.attempt)).is_some_and(|words| words.contains(&entry)),
        "the escalation reaches the requester without its Words copy"
    );
    world.close();
}

#[test]
fn a_restored_held_row_holds_its_idle_task_again() {
    let (mut world, _, change) = failed_production(REASON);
    world.drain_cut();
    let mut task = Box::new(live_task(&world, change).clone());
    task.phase = tasks::Phase::Active(tasks::Active::Idle);
    task.escalation = tasks::Escalation::Unheld { revision: task.revisions.hold };
    let mut header = world.store.header();
    header.commits += 1;
    world.store.pending.push_back((
        header.commits,
        Box::new([
            engine::Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(task)))),
            engine::Write::Save(Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(
                header,
            )))),
        ]),
    ));
    world.store.apply();
    world.restart(true, true);
    for _ in 0..STEPS {
        world.tick();
        if matches!(live_task(&world, change).phase, tasks::Phase::Held { .. }) && world.store.pending.is_empty() {
            break;
        }
    }
    assert_eq!(account(&world, change), REASON);
    assert!(matches!(
        change_row(&world, change).change.state,
        State::Held { hold: temper_engine_domain_forge_change::Hold { cause: Cause::Failed, .. }, .. }
    ));
    world.close();
}
