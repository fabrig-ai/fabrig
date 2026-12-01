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
        }),
    ));
    let [holding] = live_row(&world, task).connector_holdings.as_ref() else { panic!("the topic reached its holder") };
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
                Some((*to, *holder, subject.as_ref(), *generation, *news))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(notifications, [(OWNER, task, SUBJECT, GENERATION, receipt)]);
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    let holding = &live_row(&world, task).connector_holdings[0];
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
    const TIMER: skein_lib::Duration = skein_lib::Duration::from_secs(1);
    let mut world = topic_world(189, true);
    let (task, attempt) = jig_core_world::fixtures::run(&world);
    world.send(root::Event::connector_up(
        OWNER,
        Up::Topics(topics::Up::Hold {
            task,
            subject: SUBJECT.into(),
            generation: GENERATION,
            line: b"Read the report".as_slice().into(),
        }),
    ));
    let env = world.env();
    let until = tasks::DeferUntil::At { at: skein_lib::Wall::from_nanos(env.wall.as_nanos() + TIMER.as_nanos()) };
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
                Some((*to, *holder, subject.as_ref(), *generation, *news))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(notifications, [(OWNER, task, SUBJECT, GENERATION, topics::HoldingNews::Deferred)]);
    root::accept_engine_outputs(&mut world.domain, &env, out);
    world.drain();
    let row = live_row(&world, task);
    let deferral = row.connector_holdings[0].state.deferral.as_ref().expect("deferred generation was kept");
    assert_eq!(deferral.until, until);
    assert!(row.subscriptions.iter().any(|watch| Some(watch.number) == deferral.condition));
    world.advance(TIMER);
    assert!(world.inbound.iter().any(|word| word.kind == tasks::MessageKind::HoldingMet));
}
