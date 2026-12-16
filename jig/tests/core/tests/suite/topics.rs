use jig_core_world::fixtures::live_row;
use jig_core_world::world::Setup;
use jig_core_world::world::{World, fixture};
use jig_domain_authority as authority;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{Queue, ReplyTo, Token};

fn topic_world(seed: u64, grant: bool) -> World {
    let (mut configuration, limits) = fixture(seed, false);
    configuration.first.topics = Box::new([connector::TopicSpec {
        topic: 1,
        offered: true,
        resources: Box::new([jig_test_connector_kit::path(1, 1)]),
    }]);
    let read_grant = authority::Grant {
        connector: 1,
        kind: 0,
        pattern: authority::Pattern { segments: Box::new([]), last: authority::Last::Open(Box::new([])) },
    };
    let mut rules = configuration.core.defaults.rules.clone();
    rules.ceiling.grants = Box::new([read_grant.clone()]);
    let mut policy = configuration.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.grants = Box::new([read_grant.clone()]);
    policy.roles[0].authority.grants = if grant { Box::new([read_grant]) } else { Box::new([]) };
    let mut domain = authority::Domain::new(rules, limits.engine.authority).expect("topic rules");
    let mut out = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = domain.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(domain.rules().clone(), *domain.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    World::new(Setup { seed, configuration: Some(configuration), limits, ..Setup::default() })
}

fn subscribe(world: &mut World, topic: u16) {
    world.send(root::Event::TopicCall { to: ReplyTo::new(Token::new(801)), key: world.call_key(1), number: 1, topic });
}

fn news(world: &mut World, importance: u16) {
    world.send(root::Event::Connector {
        number: 1,
        event: connector::Event::System(connector::SystemEvent::News {
            topic: 1,
            importance,
            origin: connector::Origin::Other,
        }),
    });
}

#[test]
fn a_topic_call_under_a_read_grant_subscribes_the_task() {
    let mut world = topic_world(181, true);
    subscribe(&mut world, 1);
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::Subscribed { .. }))));
    let task = world.call_key(1).task;
    assert!(
        live_row(&world, task)
            .subscriptions
            .iter()
            .any(|subscription| { subscription.kind == tasks::SubscriptionKind::Topic { connector: 1, topic: 1 } })
    );
}

#[test]
fn a_topic_call_without_a_read_grant_is_denied_naming_the_grant() {
    let mut world = topic_world(182, false);
    subscribe(&mut world, 1);
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::ToolDenied { findings, .. }))
        if findings.contains(&authority::Finding::Grant { source: authority::Source::Task })));
    assert!(live_row(&world, world.call_key(1).task).subscriptions.is_empty());
}

#[test]
fn a_topic_not_offered_to_agents_is_refused_to_the_run() {
    let mut world = topic_world(183, true);
    subscribe(&mut world, 2);
    assert!(matches!(
        world.answers.last(),
        Some((_, _, core::CallPart::SubscriptionRefused(tasks::Problem { why: tasks::Refusal::Subscription, .. })))
    ));
    assert!(live_row(&world, world.call_key(1).task).subscriptions.is_empty());
}

#[test]
fn news_on_a_subscribed_topic_reaches_the_tasks_inbox() {
    let mut world = topic_world(184, true);
    subscribe(&mut world, 1);
    let subscription = live_row(&world, world.call_key(1).task).subscriptions[0].number;
    news(&mut world, 2);
    let message = live_row(&world, world.call_key(1).task)
        .inbox
        .iter()
        .find(|word| word.kind == tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes })
        .expect("classified news in task inbox");
    assert_eq!(message.words.as_ref(), b"News on topic 1");
    assert!(
        world
            .inbound
            .iter()
            .any(|word| word.kind == tasks::MessageKind::News { subscription, class: tasks::NewsClass::Wakes })
    );
}

#[test]
fn dropped_news_reaches_no_inbox() {
    let mut world = topic_world(185, true);
    subscribe(&mut world, 1);
    let before = live_row(&world, world.call_key(1).task).inbox.clone();
    news(&mut world, 0);
    assert_eq!(live_row(&world, world.call_key(1).task).inbox, before);
}

#[test]
fn unsubscribing_a_topic_ends_it_at_the_connector() {
    let mut world = topic_world(186, true);
    subscribe(&mut world, 1);
    let subscription = live_row(&world, world.call_key(1).task).subscriptions[0].number;
    world.send(world.run_act(
        world.call_key(2),
        ReplyTo::new(Token::new(802)),
        ops::Op::Unsubscribe { subscription },
        None,
    ));
    assert!(matches!(world.answers.last(), Some((_, _, core::CallPart::Unsubscribed))));
    assert!(!world.store.rows.contains_key(&root::Key::Connector {
        number: 1,
        key: connector::RecordKey::Subscription { topic: 1, task: world.call_key(1).task }
    }));
}

#[test]
fn ending_a_task_ends_its_topic_at_the_connector() {
    let mut world = topic_world(187, true);
    subscribe(&mut world, 1);
    let task = world.call_key(1).task;
    crate::parking::finish_and_close(&mut world, 0, b"done", 59);
    assert!(
        !world.store.rows.contains_key(&root::Key::Connector {
            number: 1,
            key: connector::RecordKey::Subscription { topic: 1, task },
        })
    );
}

#[test]
fn holding_news_routes_to_the_owner_in_the_fence_decision() {
    use jig_domain_contract::{Ask, Connector, Up, topics};

    const OWNER: u16 = 1;
    const SUBJECT: &[u8] = b"review";
    const GENERATION: u64 = 4;
    let mut world = topic_world(188, true);
    let (task, attempt) = jig_core_world::fixtures::run(&world);
    world.send(root::Event::connector_up(
        OWNER,
        Up::Topics(topics::Up::Hold {
            task,
            subject: SUBJECT.into(),
            generation: GENERATION,
            line: b"Read the report".as_slice().into(),
            wakes: true,
        }),
    ));
    let [holding] = live_row(&world, task).connector_holdings() else { panic!("the topic reached its holder") };
    let entry = holding.entry.expect("core numbered the holding");
    assert!(holding.state.heard.is_none());
    assert!(world.inbound.iter().any(|word| word.number == entry && word.kind == tasks::MessageKind::Holding));
    let env = world.env();
    let event = root::port_input(root::Event::Turn {
        channel: Token::new(7),
        task,
        attempt,
        turn: 1,
        cumulative: 1,
        read: Some(entry),
        transcript: b"I heard it".as_slice().into(),
        opens_window: true,
        refused: Box::new([]),
    })
    .expect("turn port input");
    let mut out = Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    let receipt =
        topics::HoldingNews::Heard { attempt: u32::try_from(attempt).expect("fixture attempt"), at: env.wall };
    let notifications: Vec<_> = out
        .iter()
        .filter_map(|request| {
            if let core::Request::Ask(
                Connector(to),
                Ask::Topics(topics::Ask::Holding { holder, subject, generation, news }),
            ) = request
            {
                Some((*to, *holder, subject.as_ref(), *generation, news.clone()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(notifications, [(OWNER, task, SUBJECT, GENERATION, receipt)]);
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    let holding = &live_row(&world, task).connector_holdings()[0];
    assert_eq!(holding.entry, None);
    assert_eq!(
        holding.state.heard,
        Some(tasks::Heard { attempt: u32::try_from(attempt).expect("fixture attempt"), at: env.wall })
    );
}

#[test]
fn a_connector_defer_is_answered_to_its_owner_in_the_same_decision() {
    use jig_domain_contract::{Ask, Connector, Up, topics};

    const OWNER: u16 = 1;
    const SUBJECT: &[u8] = b"review";
    const GENERATION: u64 = 4;
    let mut world = topic_world(189, true);
    let (task, attempt) = jig_core_world::fixtures::run(&world);
    world.send(root::Event::connector_up(
        OWNER,
        Up::Topics(topics::Up::Hold {
            task,
            subject: SUBJECT.into(),
            generation: GENERATION,
            line: b"Read the report".as_slice().into(),
            wakes: true,
        }),
    ));
    world.hold_procedures = true;
    world.delegate();
    let watched = world.procedure.expect("delegate for review");
    let env = world.env();
    let until = tasks::DeferUntil::Task { task: watched };
    let event = root::port_input(root::Event::connector_up(
        OWNER,
        Up::Topics(topics::Up::Defer {
            task,
            subject: SUBJECT.into(),
            generation: GENERATION,
            attempt: u32::try_from(attempt).expect("fixture attempt"),
            until,
            words: b"waiting for the report".as_slice().into(),
        }),
    ))
    .expect("connector port input");
    let mut out = Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    let notifications: Vec<_> = out
        .iter()
        .filter_map(|request| {
            if let core::Request::Ask(
                Connector(to),
                Ask::Topics(topics::Ask::Holding { holder, subject, generation, news }),
            ) = request
            {
                Some((*to, *holder, subject.as_ref(), *generation, news.clone()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        notifications,
        [(
            OWNER,
            task,
            SUBJECT,
            GENERATION,
            topics::HoldingNews::Deferred {
                attempt: u32::try_from(attempt).expect("fixture attempt"),
                until,
                words: b"waiting for the report".as_slice().into(),
            }
        )]
    );
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    let row = live_row(&world, task);
    let deferral = row.connector_holdings()[0].state.deferral.as_ref().expect("deferred generation was kept");
    assert_eq!(deferral.until, until);
    assert!(row.subscriptions.iter().any(|watch| Some(watch.number) == deferral.condition));
    super::procedure_steps::decide(
        &mut world,
        watched,
        core::ProcedureStep::new(core::StepEnd::Result(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: b"reviewed".as_slice().into(),
        })),
    );
    assert!(world.inbound.iter().any(|word| word.kind == tasks::MessageKind::HoldingMet));
}

const HOLDINGS_OWNER: u16 = 1;
const GENERATION: u64 = 1;
const A: &[u8] = b"a";
const B: &[u8] = b"b";
const LINE_A: &[u8] = b"Read it";
const LINE_B: &[u8] = b"Review the other report";
const CLIPPED_HOLDINGS: &[u8] = b"What you hold, oldest first:\na: Read it\nand 1 more.\n";

fn hold(world: &mut World, task: u64, subject: &[u8], generation: u64, line: &[u8]) {
    use jig_domain_contract::{Up, topics};
    world.send(root::Event::connector_up(
        HOLDINGS_OWNER,
        Up::Topics(topics::Up::Hold { task, subject: subject.into(), generation, line: line.into(), wakes: true }),
    ));
}

fn holdings_world() -> World {
    const SEED: u64 = 190;
    // One ordinary word fills the page without spending any holdings room.
    const PAGE: u32 = 1;
    let (config, mut limits) = fixture(SEED, false);
    limits.engine.tasks.run_inbox = PAGE;
    limits.engine.brief_core_budgets.holdings = u32::try_from(CLIPPED_HOLDINGS.len()).expect("brief fixture budget");
    World::new(Setup { seed: SEED, configuration: Some(config), limits, ..Setup::default() })
}

fn holdings_section(world: &World) -> Option<&[u8]> {
    world.assignment().brief.iter().find_map(|section| {
        if let core::brief::GatherPlaced::Core { kind: core::brief::Core::Holdings, text } = section {
            Some(text.as_ref())
        } else {
            None
        }
    })
}

type Receipt = (Box<[u8]>, u64, jig_domain_contract::topics::HoldingNews);

fn first_fence(world: &mut World, read: Option<u64>) -> Vec<Receipt> {
    use jig_domain_contract::{Ask, Connector, topics};
    let (task, attempt) = jig_core_world::fixtures::run(world);
    let env = world.env();
    let event = root::port_input(root::Event::Turn {
        channel: Token::new(7),
        task,
        attempt,
        turn: 1,
        cumulative: 1,
        read,
        transcript: b"Reviewed the brief".as_slice().into(),
        opens_window: true,
        refused: Box::new([]),
    })
    .expect("turn port input");
    let mut out = Queue::uncapped();
    core::engine::step(world.domain.engine_mut(), &env.with(env.limits.engine), event, &mut out);
    assert!(
        out.iter().any(|request| matches!(request,
        core::Request::Write(core::Write::Save(core::Record::Core(core::CoreRecord::Turn(row))))
            if row.task == task && row.attempt == attempt && row.turn == 1)),
        "the first fence was accepted"
    );
    let receipts = out
        .iter()
        .filter_map(|request| {
            if let core::Request::Ask(
                Connector(HOLDINGS_OWNER),
                Ask::Topics(topics::Ask::Holding { holder, subject, generation, news }),
            ) = request
            {
                assert_eq!(*holder, task);
                Some((subject.clone(), *generation, news.clone()))
            } else {
                None
            }
        })
        .collect();
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    receipts
}

fn heard(world: &World, subject: &[u8]) -> Receipt {
    let attempt = u32::try_from(world.assignment().attempt).expect("fixture attempt");
    (subject.into(), GENERATION, jig_domain_contract::topics::HoldingNews::Heard { attempt, at: world.env().wall })
}

#[test]
fn only_the_holdings_line_that_fits_offers_its_entry() {
    let mut world = holdings_world();
    let task = world.assignment().task;
    let message = world.say(86);
    hold(&mut world, task, A, GENERATION, LINE_A);
    hold(&mut world, task, B, GENERATION, LINE_B);
    world.park_for_message(0);
    assert_eq!(world.assignment().messages.iter().map(|message| message.number).collect::<Vec<_>>(), [message]);
    assert_eq!(holdings_section(&world), Some(CLIPPED_HOLDINGS));
    let expected = heard(&world, A);
    assert_eq!(first_fence(&mut world, None), [expected]);
}

#[test]
fn a_replaced_holdings_line_credits_neither_generation() {
    let mut world = holdings_world();
    let task = world.assignment().task;
    world.say(86);
    hold(&mut world, task, A, GENERATION, LINE_A);
    world.park_for_message(0);
    hold(&mut world, task, A, GENERATION + 1, LINE_B);
    assert_eq!(first_fence(&mut world, None), []);
}

#[test]
fn a_holding_listed_and_on_the_page_is_heard_once() {
    let mut world = holdings_world();
    let task = world.assignment().task;
    hold(&mut world, task, A, GENERATION, LINE_A);
    world.park_for_message(0);
    let page = &world.assignment().messages;
    let [holding] = page.as_ref() else { panic!("holding on the page") };
    let entry = holding.number;
    let expected = heard(&world, A);
    assert_eq!(first_fence(&mut world, Some(entry)), [expected]);
}

#[test]
fn a_resuming_run_has_no_holdings_section_or_offer() {
    let mut world = holdings_world();
    let task = world.assignment().task;
    world.turn(1, 1, None, b"First turn of the conversation");
    world.say(86);
    hold(&mut world, task, A, GENERATION, LINE_A);
    world.park_for_message(1);
    assert!(!world.assignment().transcript.is_empty());
    assert_eq!(holdings_section(&world), None);
    assert_eq!(first_fence(&mut world, None), []);
}
