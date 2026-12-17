//! temper's Open chat wiring; jig owns the lifecycle's exhaustive proofs.
use super::*;
use jig_client::{contract as c, shapes};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core::{documents as d, reads};
use jig_protocol_engine_clients as clients;
use temper_engine_domain_world::{fixtures, walking};

const CHANNEL: Token = Token::new(7);
const REPLY: &[u8] = b"Here is my reply";
const DISCARDED_REPORT: &[u8] = b"This finish is not a result";
const READ: Token = Token::new(1301);

fn open_configuration(mut configuration: engine::Config) -> engine::Config {
    configuration.core.defaults.templates = fixtures::templates_ending(tasks::EndedBy::Requester);
    configuration
}

fn open_config(seed: u64) -> engine::Config {
    open_configuration(walking::config(seed))
}

fn open_chat() -> (Driver, engine::Assignment) {
    let mut driver = Driver::configured(Store::new(), [open_config(91), open_config(91)], &limits());
    driver.hello(CHANNEL);
    driver.settle();
    driver.sign_in();
    driver.settle();
    let chat = open_ask(&mut driver, QUESTION);
    ask(&mut driver, 60, chat);
    let run = driver.last_assignment();
    assert_eq!(live(&driver, run.task).flags.ended_by, tasks::EndedBy::Requester);
    (driver, run)
}

fn finish(driver: &mut Driver, run: &engine::Assignment, cumulative: u64, words: &[u8]) {
    driver.answer(
        CHANNEL,
        run.task,
        run.attempt,
        cumulative,
        tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: words.into() },
            cancel_delegates: false,
        },
        engine::Parts::none(),
    );
    driver.pump();
}

fn reply_and_finish(driver: &mut Driver, run: &engine::Assignment, read: Option<u64>, words: &[u8]) {
    driver.send(protocol::turn(CHANNEL, run.task, run.attempt, 1, 1, read, words));
    driver.pump();
    finish(driver, run, 1, DISCARDED_REPORT);
}

fn parked_chat() -> (Driver, engine::Assignment) {
    let (mut driver, run) = open_chat();
    reply_and_finish(&mut driver, &run, None, REPLY);
    (driver, run)
}

fn assignments(driver: &Driver) -> usize {
    driver.delivered.iter().filter(|delivery| matches!(delivery, Delivery::Assigned { .. })).count()
}

fn ended(driver: &Driver, task: u64) -> Option<&tasks::TaskRecord> {
    let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
    if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) = driver.store.rows.get(&key) {
        Some(row)
    } else {
        None
    }
}

fn committed_replies(driver: &Driver, task: u64, words: &[u8]) -> usize {
    driver
        .store
        .rows
        .values()
        .filter(|row| {
            matches!(row,
                Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))
                    if turn.task == task && turn.transcript.as_ref() == words
            )
        })
        .count()
}

fn assert_parked(driver: &Driver, task: u64, expected_assignments: usize) {
    let row = live(driver, task);
    assert_eq!(row.phase, tasks::Phase::Active(tasks::Active::Idle));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert!(ended(driver, task).is_none());
    assert!(!driver.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Result(result))) if result.task == task
    )));
    assert_eq!(assignments(driver), expected_assignments);
}

fn past_idle_and_backoff(driver: &mut Driver) {
    let idle_interval = charter().policy.waiting;
    let retries = driver.env.limits.tasks.retries;
    let retry_backoff = [
        retries.transient,
        retries.permanent,
        retries.run,
        retries.agent,
        retries.lost,
        retries.invalid,
        retries.infrastructure,
    ]
    .into_iter()
    .map(|retry| retry.max)
    .max()
    .expect("retry classes");
    let past_both = idle_interval.saturating_add(retry_backoff).saturating_add(Duration::from_nanos(1));
    driver.fire_at(Duration::from_nanos(driver.env.now.as_nanos()).saturating_add(past_both));
    driver.settle();
}

fn ask(driver: &mut Driver, key: u8, ask: jig_domain_people::PartyIntent) {
    driver.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new({
            let intent = ask;
            jig_domain_contract::ops::Act {
                by: jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(1400 + u64::from(key))),
                    sign_in: driver.session(),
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
    driver.pump();
}

fn read(driver: &mut Driver, read: reads::Read) -> reads::Answer {
    driver.send(engine::Event::Party(engine::PartyInput::Read {
        reply_to: ReplyTo::new(READ),
        sign_in: driver.session(),
        read: Box::new(read),
    }));
    driver.pump();
    driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::Read { reply, answer } = delivery
                && *reply == ReplyTo::new(READ)
            {
                Some(answer.clone())
            } else {
                None
            }
        })
        .expect("committed read answer")
}

fn client_me(driver: &mut Driver) -> c::Me {
    client_me_with_models(driver, client_limits(), &client_models())
}

pub(crate) fn client_me_with_models(
    driver: &mut Driver,
    bounds: jig_client::DomainLimits,
    models: &[clients::Model],
) -> c::Me {
    let reads::Answer::Document(document) = read(driver, reads::Read::Frame) else { panic!("party frame") };
    let d::Document::Frame(frame) = *document else { panic!("frame document") };
    let frame =
        clients::translate::owner::frame(&frame, skein_lib::Wall::from_nanos(86_400_000_000_000), models, &w::CEILINGS)
            .expect("encoded frame");
    let limits = jig_client_protocol_link::Limits::new(bounds, 8).expect("client bounds");
    jig_client_protocol_link::translate::documents::frame(frame, &limits).expect("client frame")
}

fn open_ask(driver: &mut Driver, words: &[u8]) -> jig_domain_people::PartyIntent {
    let me = client_me(driver);
    let chat = shapes::chat(&me, 1, c::Text::new(words.into(), u32::MAX).expect("bounded words"))
        .expect("offered Open template");
    client_request(&chat)
}

fn client_models() -> Box<[clients::Model]> {
    walking::models()
        .iter()
        .map(|model| clients::Model {
            new_until: None,
            number: 1,
            source: jig_domain_core::settings::ModelSource::Stock,
            estimated: false,
            effort: model.default_effort().map(skein_lib::bytes::copy_of),
            shown: None,
            picker: true,
            name: model.name.clone(),
            provider: None,
            window: model.window,
            output: model.output,
            efforts: model.efforts.clone(),
            description: None,
            prices: clients::Prices {
                input: model.input_price,
                cached: model.cached_price,
                cache_write: model.cache_write_price,
                output: model.output_price,
                unit: model.price_unit,
            },
            speeds: Box::default(),
            speed: None,
        })
        .collect()
}

fn client_request(ask: &c::Ask) -> jig_domain_people::PartyIntent {
    client_request_with_models(ask, client_models()).0
}

pub(crate) fn client_request_with_models(
    ask: &c::Ask,
    models: Box<[clients::Model]>,
) -> (jig_domain_people::PartyIntent, Box<[Box<[u8]>]>) {
    use jig_protocol_engine_clients::{
        Component, Event, FromTransport, Kept, Message, Request, SecretOwner, SecretsAnswer, SecretsRequest,
    };
    let ask = jig_client_protocol_link::translate::asks::ask(ask, &w::CEILINGS).expect("encoded client ask");
    let mut settings = jig_engine_clients_kit::fixtures::settings();
    settings.models = models;
    let mut out = skein_lib::Writer::new(
        usize::try_from(ask.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).expect("ask size"),
    );
    ask.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("ask bytes");
    let keyed = w::Keyed {
        key: [1; 16],
        owner: w::Owner::Jig,
        version: jig_client_protocol_wire::VERSION,
        request: out.finish(),
        value: None,
    };
    let mut out = skein_lib::Writer::new(
        usize::try_from(keyed.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"))
            .expect("request size"),
    );
    keyed.write(&jig_client_protocol_wire::CEILINGS, &mut out).expect("keyed bytes");
    let mut bounds = jig_engine_clients_kit::fixtures::limits();
    bounds.message_bytes = 1_048_576;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits: bounds };
    let mut requests = Queue::uncapped();
    let mut component = Component::new(settings, &env, &mut requests).expect("client component");
    requests.clear();
    let token = [1_u64.to_be_bytes().as_slice(), &[7; 32]].concat();
    let exchange = Token::new(900);
    component.down(
        &env,
        Event::Transport(FromTransport::Exchange {
            exchange,
            credential: Some(skein_lib::Secret::new(token.clone().into_boxed_slice())),
            via: jig_protocol_engine_clients::Via::Listener,
            source: None,
            browser: false,
            message: Message::Request(out.finish()),
        }),
        &mut requests,
    );
    let Some(Request::Secrets(SecretsRequest::Get { owner })) = requests.pop() else { panic!("credential admission") };
    assert_eq!(owner, SecretOwner::SignIn(1));
    component.down(
        &env,
        Event::Secrets(SecretsAnswer::Got {
            owner,
            value: Some(Kept {
                digest: skein_lib::Secret::new(Box::new(skein_lib::sha256::digest(&token))),
                expires: Wall::from_nanos(86_400_000_000_000),
            }),
        }),
        &mut requests,
    );
    assert!(component.up(&env, &mut requests));
    let Some(Request::Party(event)) = requests.pop() else { panic!("component decoded ask") };
    let jig_domain_core::engine::party::In::Act { act, carrying: None, models, .. } = *event else {
        panic!("people ask")
    };
    let ask = jig_domain_people::PartyIntent { scope: act.scope, ops: act.ops, compound: act.compound };
    (ask, models)
}

fn client_limits() -> jig_client::DomainLimits {
    let mut bounds = jig_client_kit::test::limits().client.domain;
    bounds.text = 64;
    bounds.turn_text = bounds.text;
    bounds.turn_bytes = bounds.text;
    bounds.rows = limits().documents.rows;
    bounds.projects = bounds.rows;
    bounds.segments = limits().documents.segments;
    bounds
}

#[test]
fn an_open_chats_first_run_opens_with_the_question_and_no_message() {
    let (_driver, run) = open_chat();
    assert!(run.transcript.is_empty(), "nothing was said before the question");
    assert!(run.messages.is_empty(), "the question is the task's opening, not an inbox message");
}

#[test]
fn an_open_chats_finish_parks_with_its_reply_and_spends_no_try() {
    let (mut driver, run) = parked_chat();
    assert_eq!(committed_replies(&driver, run.task, REPLY), 1);
    assert_eq!(kept_turns(&driver), 1);
    assert_parked(&driver, run.task, 1);
    past_idle_and_backoff(&mut driver);
    assert_parked(&driver, run.task, 1);
    assert_eq!(committed_replies(&driver, run.task, REPLY), 1);
}

#[test]
fn a_persons_words_wake_a_parked_open_chat_once() {
    const WORD: u8 = 61;
    const NEXT_REPLY: &[u8] = b"And here is my next reply";
    let (mut driver, first) = parked_chat();
    let message = driver.say(first.task, WORD);
    let next = driver.last_assignment();
    assert_eq!(assignments(&driver), 2);
    assert_eq!(next.task, first.task);
    assert!(next.attempt > first.attempt);
    assert_eq!(next.messages.len(), 1);
    assert_eq!((next.messages[0].number, next.messages[0].words.as_ref()), (message, [WORD].as_slice()));
    reply_and_finish(&mut driver, &next, Some(message), NEXT_REPLY);
    let row = live(&driver, first.task);
    assert!(row.inbox.is_empty());
    assert_eq!(row.last_message, message);
    assert_eq!(row.last_reply(), 2);
    assert!(driver.store.rows.values().any(|row| matches!(row,
        Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn)))
            if turn.task == first.task && turn.attempt == next.attempt && turn.read == Some(message)
    )));
    assert_eq!(committed_replies(&driver, first.task, REPLY), 1);
    assert_eq!(committed_replies(&driver, first.task, NEXT_REPLY), 1);
    assert_eq!(kept_turns(&driver), 2);
    assert_parked(&driver, first.task, 2);
    past_idle_and_backoff(&mut driver);
    assert_parked(&driver, first.task, 2);
}

/// The existing batch fixture supplies room for two live delegates and a compound Close.
fn delegation_driver(work: bool) -> Driver {
    let (mut configuration, mut bounds) = batch_settings(1, 1, 500, false, false, false);
    configuration = configuration.map(open_configuration);
    if work {
        owner_way_settings(&mut configuration, &mut bounds);
    }
    bounds.people.operations = 3;
    bounds.journal.writes = 8192;
    // The stored keyed request retains all three Close operations too.
    let mut store_bounds = temper_engine_domain_world::store::widest();
    store_bounds.people.operations = bounds.people.operations;
    let store = Store::with_limits(&store_bounds);
    let mut driver = Driver::configured(store, configuration, &bounds);
    driver.hello(CHANNEL);
    driver.settle();
    driver.sign_in();
    driver.settle();
    driver
}

#[test]
fn closing_an_open_chat_keeps_its_turns_and_settles_its_delegates() {
    const REASON: &[u8] = b"Chat closed";
    let mut driver = delegation_driver(false);
    let chat = open_ask(&mut driver, QUESTION);
    ask(&mut driver, 62, chat);
    let run = driver.last_assignment();
    let children = call_batch(
        &mut driver,
        &run,
        920,
        Box::new([
            report_delegate(b"cancel this report", Box::new([])),
            report_delegate(b"keep this report", Box::new([])),
        ]),
    );
    let [cancel, moved] = *children else { panic!("two delegates") };
    reply_and_finish(&mut driver, &run, None, REPLY);
    for child in [cancel, moved] {
        let delegate = assigned_task(&driver, child);
        let call = 922 + child;
        tool_call(
            &mut driver,
            &delegate,
            call,
            engine::Tool::Subscribe {
                kind: tasks::SubscriptionKind::Timer { at: skein_lib::Wall::from_nanos(u64::MAX), period: None },
            },
        );
        assert!(matches!(driver.answered(call), Some(engine::CallAnswer::Subscribed { .. })));
        park_task(&mut driver, &delegate);
    }
    driver.settle();
    assert_eq!(live(&driver, run.task).delegates.as_ref(), [cancel, moved]);
    let me = client_me(&mut driver);
    let close = shapes::close_chat(
        &me,
        1,
        run.task,
        &[
            shapes::Delegate { task: cancel, fate: shapes::Fate::Cancel },
            shapes::Delegate { task: moved, fate: shapes::Fate::Move },
        ],
        c::Text::new(REASON.into(), u32::MAX).expect("bounded reason"),
    )
    .expect("offered Close");
    let request = client_request(&close);
    let before_assignments = assignments(&driver);
    let at = driver.env.wall;
    ask(&mut driver, 63, request);
    let row = ended(&driver, run.task).expect("chat ended without advancing time");
    assert!(
        matches!(&row.phase, tasks::Phase::Ended(tasks::Ending::Cancelled { reason, result: None, .. }) if reason.as_ref() == REASON)
    );
    assert_eq!(row.ended_at, Some(at));
    assert_eq!(row.tries(), tasks::Tries::NONE);
    assert_eq!(row.last_reply(), 1);
    assert!(matches!(
        &ended(&driver, cancel).expect("cancelled delegate").phase,
        tasks::Phase::Ended(tasks::Ending::Cancelled { .. })
    ));
    assert_eq!(live(&driver, moved).requester, tasks::Party::Person(me.party.number));
    assert!(ended(&driver, moved).is_none());
    assert_eq!(assignments(&driver), before_assignments);
    assert_eq!(driver.env.wall, at);
    assert_eq!(committed_replies(&driver, run.task, REPLY), 1);
    assert_ended_conversation(&mut driver, run.task);
    let reads::Answer::Ended(past) =
        read(&mut driver, reads::Read::Turn { task: run.task, attempt: run.attempt, turn: 1 })
    else {
        panic!("ended conversation's retained turn")
    };
    let reads::EndedValue::Turn(turn) = past.value else { panic!("historical turn") };
    assert_eq!(turn.transcript.as_ref(), REPLY);
}

fn assert_ended_conversation(driver: &mut Driver, task: u64) {
    let mut from = None;
    loop {
        let reads::Answer::Tasks(page) = read(
            driver,
            reads::Read::Tasks { query: jig_test_profile::fixtures::own_tasks(), live: None, ended: from },
        ) else {
            panic!("conversation page")
        };
        let reads::EndedGroup::Rows { rows, next, .. } = &page.ended else { panic!("ended conversations") };
        if let Some(line) = rows.iter().find(|line| line.chip.number == task) {
            assert_eq!(line.conversation.as_ref().expect("ended conversation's replies").unread, d::Count::Known(1));
            return;
        }
        from = Some(next.clone().expect("ended conversation continuation"));
    }
}

#[test]
fn a_goals_delegate_still_ends_by_its_result_beside_open_chats() {
    const RESULT: &[u8] = b"goal delegate done";
    let mut driver = delegation_driver(true);
    let method =
        std::str::from_utf8(OWNER_GRAPH).expect("owner way text").replace("start = 'director'", "start = 'owner'");
    driver.adopt_way_home(
        63,
        &[
            (b".temper/ways.toml", b"offer = ['owners']\n"),
            (b".temper/ways/owners.toml", method.as_bytes()),
            (b".temper/charters/fixture.md", b"+++\nsettings = 'fixture'\n+++\nReport in the fixture.\n"),
        ],
        &[],
    );
    let mut work = temper_engine_domain_world::starting::call(Some(b"owners"));
    work.words = b"make a goal".as_slice().into();
    work.values.budget = Some(tasks::TemplateBudget::Amount(150));
    let goal = driver.start_work(64, work);
    let run = assigned_task(&driver, goal);
    assert_eq!(live(&driver, run.task).label, shapes::GOAL);
    assert_eq!(live(&driver, run.task).flags.ended_by, tasks::EndedBy::Result);
    let member = driver.recipe_member(run.task, b"report", report_delegate(b"goal report", Box::new([])));
    let child = call_batch(&mut driver, &run, 921, Box::new([member]))[0];
    park_task(&mut driver, &run);
    let delegate = assigned_task(&driver, child);
    assert_eq!(live(&driver, child).flags.ended_by, tasks::EndedBy::Result);
    finish(&mut driver, &delegate, 0, RESULT);
    assert_eq!(
        ended(&driver, child).expect("delegate ended").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: RESULT.into()
        }))
    );
    assert_eq!(ended(&driver, child).expect("delegate ended").tries(), tasks::Tries::NONE);
    assert!(live(&driver, run.task).inbox.iter().any(|message| message.from == tasks::Party::Task(child)
        && message.kind == tasks::MessageKind::Result(tasks::ResultKind::Report { raised: Box::new([]) })
        && message.words.as_ref() == RESULT));
    assert!(driver.transactions.iter().any(|writes| {
        writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) if row.number == child))
            && writes.iter().any(|write| matches!(write, Write::Save(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row))))
                if row.number == run.task && row.inbox.iter().any(|message| message.from == tasks::Party::Task(child) && message.words.as_ref() == RESULT)))
    }));
    assert_eq!(assignments(&driver), 3, "goal, delegate, goal woken by result");
    let resumed = driver.last_assignment();
    finish(&mut driver, &resumed, 0, RESULT);
    assert_eq!(
        ended(&driver, run.task).expect("goal ends by result").phase,
        tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: RESULT.into()
        }))
    );
    assert_eq!(assignments(&driver), 3);
}

#[test]
fn an_open_chat_on_a_program_endpoint_starts() {
    let mut driver = Driver::configured(Store::new(), [open_config(91), open_config(91)], &limits());
    let mut program_bounds = protocol::bounds();
    program_bounds.program_endpoints = Box::new([charter().policy.model.endpoint]);
    let program_hello = jig_domain_link::Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        jobs: Box::default(),
        slots: 1,
        stop_bound: Duration::from_millis(100),
        workstreams: Box::new([]),
        hosting: Box::new([]),
        bounds: program_bounds,
    };
    driver.send(engine::Event::Worker(engine::WorkerInput::Link {
        channel: CHANNEL,
        link: engine::Link::Hello { worker: 0, hello: program_hello },
    }));
    driver.settle();
    driver.sign_in();
    driver.settle();
    let chat = open_ask(&mut driver, QUESTION);
    ask(&mut driver, 65, chat);
    let task = driver
        .delivered
        .iter()
        .rev()
        .find_map(|delivery| {
            if let Delivery::WebReply {
                reply: people::Reply::Outcome(people::Outcome::Created { first, .. }), ..
            } = delivery
            {
                Some(*first)
            } else {
                None
            }
        })
        .expect("chat created");
    assert_eq!(assignments(&driver), 1);
    assert_eq!(driver.last_assignment().task, task);
    assert_eq!(live(&driver, task).tries(), tasks::Tries::NONE);
    assert_eq!(live(&driver, task).attempt, 1);
    assert!(ended(&driver, task).is_none());
    let reads::Answer::Document(document) = read(&mut driver, reads::Read::Task { task }) else { panic!("task read") };
    let d::Document::Task(document) = *document else { panic!("task document") };
    assert_eq!(document.run_wait, None);
}

#[test]
fn an_open_chat_that_meets_a_bound_is_held_and_stays_open() {
    let (mut driver, run) = open_chat();
    super::exceeded::meets_bound(&mut driver, &run, host::Bound::Reasoning);
    super::exceeded::assert_held(&driver, &run, tasks::Bound::Reasoning);
    past_idle_and_backoff(&mut driver);
    super::exceeded::assert_held(&driver, &run, tasks::Bound::Reasoning);
    assert_eq!(live(&driver, run.task).flags.ended_by, tasks::EndedBy::Requester);
    assert!(ended(&driver, run.task).is_none());
}
