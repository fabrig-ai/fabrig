//! The engine's local slots and worker-only charters at the fleet boundary.

use jig_domain_fleet::{self as fleet, Answer, Domain, Event, HostKind, Kinds, Limits, Request};
use jig_domain_link::{Bounds, Hello, Hosting, Member, Membership, Phase, SourceName};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};

const ENGINE: Token = Token::new(7);
const OWN_WORKER: u32 = 2;
const OWN_POSITION: u32 = OWN_WORKER - 1;

fn own_hello(channel: Token, slots: u32, hosting: Box<[Hosting]>) -> Event {
    Event::Hello {
        worker: OWN_POSITION,
        channel,
        hello: Hello {
            fresh: false,
            application: Box::new([]),
            reads_usage: true,
            models: false,
            jobs: Box::new([]),
            slots,
            stop_bound: Duration::ZERO,
            bounds: jig_fleet_world::fixtures::bounds(),
            workstreams: Box::new([]),
            hosting,
        },
    }
}

fn fleet_with_own_worker(limits: &Limits) -> Domain {
    jig_fleet_world::fixtures::domain_for(limits, jig_fleet_world::fixtures::needs(), Some(OWN_WORKER))
}

#[test]
fn only_the_configured_own_worker_hello_opens_engine_slots() {
    // Which of the engine's limit, the worker setting and the hello limits admission?
    for (own_worker, cap, places, offered, expected) in [
        (Some(OWN_WORKER), 2, 3, 3, Some((HostKind::Engine, 2))),
        (Some(OWN_WORKER), 2, 1, 3, Some((HostKind::Engine, 1))),
        (Some(OWN_WORKER), 2, 3, 1, Some((HostKind::Engine, 1))),
        (Some(OWN_WORKER), 0, 3, 3, None),
        (None, 2, 3, 3, Some((HostKind::Worker, 3))),
    ] {
        let limits = Limits { engine_slots: cap, ..jig_fleet_world::LIMITS };
        let mut domain = jig_fleet_world::fixtures::domain_for(&limits, jig_fleet_world::fixtures::needs(), own_worker);
        domain.configure_workers(
            Membership::new(
                Box::new([
                    Member { number: 1, name: b"remote".as_slice().into(), places: 1, withdrawn: false },
                    Member { number: OWN_WORKER, name: b"local".as_slice().into(), places, withdrawn: false },
                ]),
                limits.configured_workers,
                limits.worker_name_bytes,
            )
            .unwrap(),
        );
        assert!(domain.host_views().is_empty(), "construction does not admit a host");
        let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
        let mut out = Queue::uncapped();
        let source = SourceName::new(b"provider").unwrap();
        fleet::step(&mut domain, &env, Event::Sources { sources: Box::new([source]) }, &mut out);
        fleet::step(&mut domain, &env, own_hello(ENGINE, offered, Box::new([])), &mut out);
        let hosts = domain.host_views();
        assert_eq!(hosts.get(0).map(|host| (host.kind, host.slots)), expected);
        match expected {
            Some((HostKind::Engine, _)) => {
                assert!(out.is_empty(), "engine host receives no sources");
                assert!(!domain.awaiting_logins(ENGINE));
            }
            Some((HostKind::Worker, _)) => {
                assert_eq!(
                    out.pop(),
                    Some(Request::Sources {
                        channel: ENGINE,
                        sources: Box::new([source]),
                        admission: Some(fleet::WorkerAdmission { worker: OWN_POSITION, reply_bound: None })
                    })
                );
                assert!(domain.awaiting_logins(ENGINE));
            }
            None => assert_eq!(
                out.pop(),
                Some(Request::Refuse {
                    channel: ENGINE,
                    hello: Some(fleet::HelloRefused {
                        why: fleet::HelloRefusal::Position { worker: OWN_POSITION },
                        figures: None
                    }),
                })
            ),
        }
        let mut external = own_hello(Token::new(0), 1, Box::new([]));
        let Event::Hello { worker, .. } = &mut external else { unreachable!() };
        *worker = 0;
        fleet::step(&mut domain, &env, external, &mut out);
        assert_eq!(
            out.pop(),
            Some(Request::Sources {
                channel: Token::new(0),
                sources: Box::new([source]),
                admission: Some(fleet::WorkerAdmission { worker: 0, reply_bound: None })
            })
        );
        let hosts = domain.host_views();
        assert_eq!(hosts.get(0).map(|host| (host.channel, host.kind)), Some((Token::new(0), HostKind::Worker)));
    }
}

fn step(domain: &mut Domain, limits: Limits, event: Event) -> Vec<Request> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    fleet::step(domain, &env, event, &mut out);
    let mut requests = Vec::new();
    while let Some(request) = out.pop() {
        if let Request::Sources { channel, sources, .. } = request {
            assert!(sources.is_empty());
            fleet::step(domain, &env, Event::Logins { channel, logins: Box::new([]) }, &mut out);
        } else {
            requests.push(request);
        }
    }
    domain.reclaim();
    requests
}

fn place(domain: &mut Domain, limits: Limits) -> Vec<Request> {
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    fleet::resume(domain, &env, true, &mut out);
    let mut requests = Vec::new();
    while let Some(request) = out.pop() {
        if let Request::Sources { channel, sources, .. } = request {
            assert!(sources.is_empty());
            fleet::step(domain, &env, Event::Logins { channel, logins: Box::new([]) }, &mut out);
        } else {
            requests.push(request);
        }
    }
    domain.reclaim();
    requests
}

#[test]
#[expect(clippy::too_many_lines, reason = "the story compares engine and worker restoration in the same restart")]
fn a_run_placed_on_the_engine_slots_is_settled_as_not_started_by_a_restart_before_its_first_turn() {
    let limits = Limits { workers: 2, engine_slots: 1, ..jig_fleet_world::LIMITS };
    let mut domain = fleet_with_own_worker(&limits);
    let task = Token::new(1);
    let attempt = Token::new(2);
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Start {
                placement: None,
                version: jig_domain_fleet::Version { charter: 1, revision: 1 },
                grants: Box::new([]),
                reply_to: ReplyTo::new(attempt),
                run: task,
                attempt,
                workstream: 1,
                kinds: Kinds::Engine,
                assignment: refs()
            }
        )
        .len(),
        0
    );
    assert_eq!(place(&mut domain, limits), []);
    assert_eq!(domain.waiting(), 1, "the charter waits for the own worker's hello");
    assert_eq!(step(&mut domain, limits, own_hello(ENGINE, 1, Box::new([]))), []);
    assert_eq!(
        place(&mut domain, limits),
        vec![
            Request::Assign {
                channel: ENGINE,
                kind: HostKind::Engine,
                run: task,
                attempt,
                activation: attempt.raw(),
                assignment: refs()
            },
            Request::Placed { run: task, attempt },
        ]
    );
    assert_eq!(step(&mut domain, limits, Event::Lost { channel: ENGINE }).len(), 0);
    assert_eq!(domain.attempts(), 1, "the claim is kept after loss");
    let until = Time::ZERO.saturating_add(limits.grace);
    assert_eq!(
        domain.attempt_views().get(0).unwrap().placement,
        fleet::Placement::Adrift { channel: Some(ENGINE), until }
    );
    let new_link = Token::new(8);
    assert_eq!(
        step(
            &mut domain,
            limits,
            own_hello(new_link, 1, Box::new([Hosting { run: task, attempt, phase: Phase::Starting }]))
        ),
        []
    );
    assert!(domain.owns_attempt(new_link, task, attempt));
    assert!(!domain.owns_attempt(ENGINE, task, attempt));
    let mut restarted = fleet_with_own_worker(&limits);
    assert_eq!(
        step(
            &mut restarted,
            limits,
            Event::Adopt {
                kept_part: 0,
                job: None,
                kept_output: 0,
                worker: None,
                holds: Box::new([]),
                grants: Box::new([]),
                reply_to: ReplyTo::new(attempt),
                run: task,
                attempt,
                kept: 0,
                kind: HostKind::Engine,
                worked: false
            }
        ),
        vec![Request::NotStarted { to: ReplyTo::new(attempt), run: task, attempt }]
    );
    let mut restarted_with_work = fleet_with_own_worker(&limits);
    assert_eq!(
        step(
            &mut restarted_with_work,
            limits,
            Event::Adopt {
                kept_part: 0,
                job: None,
                kept_output: 0,
                worker: None,
                holds: Box::new([]),
                grants: Box::new([]),
                reply_to: ReplyTo::new(attempt),
                run: task,
                attempt,
                kept: 0,
                kind: HostKind::Engine,
                worked: true,
            }
        ),
        vec![Request::Lost { to: ReplyTo::new(attempt), run: task, attempt }]
    );
}

#[test]
fn a_charter_for_workers_only_waits_while_only_engine_slots_are_free() {
    let limits = Limits { workers: 2, engine_slots: 1, ..jig_fleet_world::LIMITS };
    let mut domain = fleet_with_own_worker(&limits);
    assert_eq!(step(&mut domain, limits, own_hello(ENGINE, 1, Box::new([]))), []);
    let task = Token::new(3);
    let attempt = Token::new(4);
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Start {
                placement: None,
                version: jig_domain_fleet::Version { charter: 1, revision: 1 },
                grants: Box::new([]),
                reply_to: ReplyTo::new(attempt),
                run: task,
                attempt,
                workstream: 3,
                kinds: Kinds::Workers,
                assignment: refs()
            }
        )
        .len(),
        0
    );
    assert_eq!(place(&mut domain, limits).len(), 0);
    assert_eq!(domain.waiting(), 1);
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Hello {
                worker: 0,
                channel: Token::new(5),
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds: jig_fleet_world::fixtures::bounds(),
                    slots: 1,
                    stop_bound: Duration::from_secs(1),
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                }
            }
        )
        .len(),
        0
    );
    assert_eq!(
        place(&mut domain, limits),
        vec![
            Request::Assign {
                channel: Token::new(5),
                kind: HostKind::Worker,
                run: task,
                attempt,
                activation: attempt.raw(),
                assignment: refs()
            },
            Request::Placed { run: task, attempt },
        ]
    );
}

#[test]
fn a_worker_holding_the_workstream_is_preferred_over_a_free_engine_slot() {
    let limits = Limits { workers: 2, engine_slots: 1, ..jig_fleet_world::LIMITS };
    let mut domain = fleet_with_own_worker(&limits);
    assert_eq!(step(&mut domain, limits, own_hello(ENGINE, 1, Box::new([]))), []);
    let task = Token::new(9);
    let attempt = Token::new(10);
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Hello {
                worker: 0,
                channel: Token::new(11),
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds: jig_fleet_world::fixtures::bounds(),
                    slots: 1,
                    stop_bound: Duration::from_secs(1),
                    workstreams: Box::new([9]),
                    hosting: Box::new([]),
                }
            }
        )
        .len(),
        0
    );
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Start {
                placement: None,
                version: jig_domain_fleet::Version { charter: 1, revision: 1 },
                grants: Box::new([]),
                reply_to: ReplyTo::new(attempt),
                run: task,
                attempt,
                workstream: 9,
                kinds: Kinds::Both,
                assignment: refs()
            }
        )
        .len(),
        0
    );
    assert_eq!(
        place(&mut domain, limits),
        vec![
            Request::Assign {
                channel: Token::new(11),
                kind: HostKind::Worker,
                run: task,
                attempt,
                activation: attempt.raw(),
                assignment: refs()
            },
            Request::Placed { run: task, attempt },
        ]
    );
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Answer {
                channel: Token::new(11),
                run: task,
                attempt,
                answer: Answer::Busy,
                terminal: jig_fleet_world::fixtures::terminal(Answer::Busy, Token::new(12)),
            }
        ),
        vec![Request::Drop { part: jig_fleet_world::fixtures::answer_part(Token::new(12)) }]
    );
    assert_eq!(
        place(&mut domain, limits),
        vec![
            Request::Assign {
                channel: ENGINE,
                kind: HostKind::Engine,
                run: task,
                attempt,
                activation: attempt.raw(),
                assignment: refs()
            },
            Request::Placed { run: task, attempt },
        ]
    );
}

fn refs() -> jig_domain_fleet::Assignment {
    jig_domain_fleet::Assignment { turns: Token::new(0), answered: Token::new(0) }
}

#[test]
fn a_worker_refused_for_its_agent_hosts_nothing() {
    let limits = jig_fleet_world::LIMITS;
    let mut domain = waiting_worker(limits);
    let bounds = Bounds { turns: 7, ..jig_fleet_world::fixtures::bounds() };
    assert!(matches!(
        step(
            &mut domain,
            limits,
            Event::Hello {
                worker: 0,
                channel: Token::new(5),
                hello: Hello {
                    reads_usage: true, models: false,
                    fresh: false,
                    application: Box::new([]),
                    jobs: Box::default(),
                    bounds,
                    slots: 1,
                    stop_bound: Duration::ZERO,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            }
        ).as_slice(),
        [Request::Refuse { channel, .. }] if *channel == Token::new(5)
    ));
    assert_eq!(
        domain.hello_refusals().as_slice()[0].why,
        fleet::HelloRefusal::Agent { why: fleet::AgentShortfall::Turns { charter: 1 } }
    );
    assert_eq!(place(&mut domain, limits).len(), 0);
    assert_eq!(domain.workers(), 0);
    assert_eq!(domain.waiting(), 1);
}

fn worker_needs() -> fleet::Needs {
    use fleet::{CharterNeeds, ModelNeed, Needs};
    Needs {
        charters: Box::new([CharterNeeds {
            version: jig_domain_fleet::Version { charter: 1, revision: 1 },
            kinds: Kinds::Workers,
            models: Box::new([ModelNeed { endpoint: 1, name: b"model".as_slice().into(), window: 8192, output: 1024 }]),
            turns: 8,
            time: Duration::from_secs(60),
            waiting: Duration::from_secs(10),
            change_reserve: None,
        }]),
        spend: 100,
        message_bytes: 64,
        start_messages: 4,
        unacknowledged: 2,
    }
}

fn waiting_worker(limits: Limits) -> Domain {
    let mut domain = jig_fleet_world::fixtures::domain(&limits, worker_needs());
    assert_eq!(
        step(
            &mut domain,
            limits,
            Event::Start {
                placement: None,
                version: jig_domain_fleet::Version { charter: 1, revision: 1 },
                grants: Box::new([]),
                reply_to: ReplyTo::new(Token::new(2)),
                run: Token::new(1),
                attempt: Token::new(2),
                workstream: 1,
                kinds: Kinds::Workers,
                assignment: refs(),
            }
        )
        .len(),
        0
    );
    domain
}

#[test]
fn startup_and_hello_check_only_the_charters_for_the_host_kind() {
    for (kinds, kind, applies) in [
        (Kinds::Workers, HostKind::Worker, true),
        (Kinds::Workers, HostKind::Engine, false),
        (Kinds::Engine, HostKind::Worker, false),
        (Kinds::Engine, HostKind::Engine, true),
        (Kinds::Both, HostKind::Worker, true),
        (Kinds::Both, HostKind::Engine, true),
    ] {
        let mut needs = worker_needs();
        needs.charters[0].kinds = kinds;
        let bounds = Bounds { turns: 7, ..jig_fleet_world::fixtures::bounds() };
        let expected = applies.then_some(fleet::AgentShortfall::Turns { charter: 1 });
        assert_eq!(fleet::shortfall(&needs, &bounds, kind), expected);
        let limits = Limits { engine_slots: 1, ..jig_fleet_world::LIMITS };
        let mut domain = jig_fleet_world::fixtures::domain_for(&limits, needs, Some(OWN_WORKER));
        let channel = match kind {
            HostKind::Engine => ENGINE,
            HostKind::Worker => Token::new(5),
        };
        let requests = step(
            &mut domain,
            limits,
            Event::Hello {
                worker: if kind == HostKind::Engine { OWN_POSITION } else { 0 },
                channel,
                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: Box::default(),
                    bounds,
                    slots: 1,
                    stop_bound: Duration::ZERO,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            },
        );
        if let Some(why) = expected {
            assert!(matches!(requests.as_slice(), [Request::Refuse { channel: actual, .. }] if *actual == channel));
            assert_eq!(domain.hello_refusals().as_slice()[0].why, fleet::HelloRefusal::Agent { why });
        } else {
            assert_eq!(requests.len(), 0);
            assert!(domain.hello_refusals().is_empty());
        }
    }
}

#[test]
fn the_global_message_bound_applies_only_when_a_charter_does() {
    let needs = worker_needs();
    let adequate = Bounds { message_bytes: 64, ..jig_fleet_world::fixtures::bounds() };
    assert_eq!(fleet::shortfall(&needs, &adequate, HostKind::Worker), None);
    let short = Bounds { message_bytes: 63, ..adequate };
    assert_eq!(fleet::shortfall(&needs, &short, HostKind::Worker), Some(fleet::AgentShortfall::Message));
    assert_eq!(fleet::shortfall(&needs, &short, HostKind::Engine), None);
}
