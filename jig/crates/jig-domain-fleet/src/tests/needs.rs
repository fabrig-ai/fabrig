use super::*;
use crate::{AgentShortfall, Bounds, CharterNeeds, EndpointBound, ModelNeed, Needs};

fn needs_window(window: u32) -> Needs {
    Needs {
        charters: Box::new([CharterNeeds {
            version: crate::Version { charter: 1, revision: 1 },
            kinds: Kinds::Workers,
            models: Box::new([ModelNeed { endpoint: 1, name: b"model".as_slice().into(), window, output: 1024 }]),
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
fn bounds_window(window: u32) -> Bounds {
    Bounds {
        program_endpoints: Box::new([]),
        endpoints: Box::new([EndpointBound { endpoint: 1, window, output: 1024 }]),
        turns: 8,
        spend: 100,
        time: Duration::from_secs(60),
        waiting: Duration::from_secs(10),
        checks: Duration::from_secs(5),
        message_bytes: 64,
        inbox: 4,
        unacknowledged: 2,
        reply_bytes: None,
    }
}
#[test]
fn only_numbered_charter_bounds_require_turns_or_time_from_the_fleet() {
    let mut needs = needs_window(4096);
    let bounds = Bounds { turns: 1, time: Duration::from_secs(1), ..bounds_window(4096) };
    let kind = HostKind::Worker;
    assert_eq!(crate::shortfall(&needs, &bounds, kind), Some(AgentShortfall::Turns { charter: 1 }));
    needs.charters[0].turns = 0;
    assert_eq!(crate::shortfall(&needs, &bounds, kind), Some(AgentShortfall::Time { charter: 1 }));
    needs.charters[0].time = Duration::ZERO;
    assert_eq!(crate::shortfall(&needs, &bounds, kind), None);
}

fn hello(bounds: Bounds) -> Hello {
    Hello {
        fresh: false,
        application: Box::new([]),
        reads_usage: true,
        models: false,
        jobs: Box::default(),
        stop_bound: Duration::from_nanos(1),
        slots: 2,
        workstreams: Box::new([]),
        hosting: Box::new([]),
        bounds,
    }
}
fn rejected(needs: Needs, bounds: Bounds) -> HelloRefusal {
    let expected = crate::shortfall(&needs, &bounds, HostKind::Worker).expect("agent shortfall");
    let figures = crate::figures(&needs, &bounds, HostKind::Worker, expected);
    let mut h = Harness::with_needs(LIMITS, needs);
    assert_eq!(
        &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }),
        &[Request::Refuse {
            channel: C1,
            hello: Some(crate::HelloRefused { why: HelloRefusal::Agent { why: expected }, figures })
        }]
    );
    let actual = refusal(&h);
    assert_eq!(actual, HelloRefusal::Agent { why: expected });
    actual
}
#[test]
fn a_live_claims_reply_bound_is_its_hosts_hello() {
    for reply_bytes in [Some(4096), None] {
        let mut bounds = bounds_window(8192);
        bounds.reply_bytes = reply_bytes;
        let hello = hello(bounds);
        let mut h = Harness::with_needs(LIMITS, needs_window(8192));
        assert!(h.step(Event::Hello { worker: 0, channel: C1, hello }).is_empty());
        assert_eq!(h.place(R1, A1, 1), C1);
        assert_eq!(h.domain.reply_bound(R1, A1), reply_bytes);
        assert_eq!(h.domain.reply_bound(R1, A2), None);
        h.step(Event::Lost { channel: C1 });
        assert_eq!(h.domain.reply_bound(R1, A1), None);
    }
}

#[test]
fn a_need_past_its_endpoints_window_falls_short_even_with_less_output() {
    let mut bounds = bounds_window(8191);
    bounds.endpoints[0].output = 1023;
    assert_eq!(
        rejected(needs_window(8192), bounds),
        HelloRefusal::Agent { why: AgentShortfall::Window { charter: 1, model: 0 } }
    );
}
#[test]
fn a_need_on_no_served_endpoint_leaves_the_charter_ineligible() {
    let mut bounds = bounds_window(8192);
    bounds.endpoints[0].endpoint = 2;
    let mut h = Harness::with_needs(LIMITS, needs_window(8192));
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }).is_empty());
    assert_eq!(h.domain.workers(), 1);
    assert_eq!(h.domain.free_kind(Kinds::Workers, 1, crate::Version { charter: 1, revision: 1 }), None);
    assert_eq!(
        h.domain.probe(
            Kinds::Workers,
            1,
            crate::Version { charter: 1, revision: 1 },
            &needs_window(8192).charters[0].models,
            &[],
            None
        ),
        None
    );
    assert!(h.start(R1, A1, 1).is_empty());
    assert!(h.settle().is_empty());
}
#[test]
fn a_worker_whose_inbox_holds_fewer_than_a_start_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.inbox = 3;
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Inbox });
}
#[test]
fn a_worker_whose_checks_outlast_a_change_reserve_is_refused() {
    let mut needs = needs_window(8192);
    needs.charters[0].change_reserve = Some(Duration::from_secs(4));
    assert_eq!(
        rejected(needs, bounds_window(8192)),
        HelloRefusal::Agent { why: AgentShortfall::Checks { charter: 1 } }
    );
}
#[test]
fn a_hello_waits_for_restored_needs_then_adopts_its_listed_run_once() {
    let mut configured = needs_window(8192);
    configured.charters[0].change_reserve = Some(Duration::from_secs(10));
    let mut restored = configured.clone();
    restored.charters[0].change_reserve = Some(Duration::from_secs(60));
    let mut h = Harness::unrestored(LIMITS, 0, configured, None);
    let mut bounds = bounds_window(8192);
    bounds.checks = Duration::from_secs(60);
    let mut report = hello(bounds);
    report.hosting = Box::new([Hosting { run: R1, attempt: A1, phase: Phase::Active }]);
    assert!(h.adopt(R1, A1).is_empty());
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: report }).is_empty());
    assert_eq!(h.domain.workers(), 0);
    // One held hello per channel; a repeated report cannot repeat Sources or admission.
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }).is_empty());
    step(&mut h.domain, &h.env, Event::Needs(restored), &mut h.out);
    assert_eq!(h.out.len(), 2);
    assert_eq!(h.out.pop(), Some(Request::Placed { run: R1, attempt: A1 }));
    assert_eq!(
        h.out.pop(),
        Some(Request::Sources {
            channel: C1,
            sources: Box::new([]),
            admission: Some(crate::WorkerAdmission { worker: 0, reply_bound: None })
        })
    );
    assert_eq!(h.domain.workers(), 1);
    let mut answered = false;
    for request in h.answer(C1, R1, A1, Answer::Parked, 1) {
        if let Request::Answered { .. } = request {
            answered = true;
        }
    }
    assert!(answered);
}

#[test]
fn held_hellos_keep_arrival_order_and_lost_channels_are_dropped() {
    let mut h =
        Harness::unrestored(Limits { engine_slots: 1, ..LIMITS }, 0, needs_window(8192), Some(OWN_POSITION + 1));
    for (worker, channel) in [(0, C2), (1, C1), (2, C3), (OWN_POSITION, ENGINE)] {
        assert!(h.step(Event::Hello { worker, channel, hello: hello(bounds_window(8192)) }).is_empty());
    }
    for channel in [C3, ENGINE] {
        assert!(h.step(Event::Lost { channel }).is_empty());
    }
    step(&mut h.domain, &h.env, Event::Needs(needs_window(8192)), &mut h.out);
    assert_eq!(h.out.len(), 2);
    assert_eq!(
        h.out.pop(),
        Some(Request::Sources {
            channel: C2,
            sources: Box::new([]),
            admission: Some(crate::WorkerAdmission { worker: 0, reply_bound: None })
        })
    );
    assert_eq!(
        h.out.pop(),
        Some(Request::Sources {
            channel: C1,
            sources: Box::new([]),
            admission: Some(crate::WorkerAdmission { worker: 1, reply_bound: None })
        })
    );
    assert_eq!(h.domain.workers(), 2);
    for host in &h.domain.host_views() {
        assert_eq!(host.kind, HostKind::Worker);
    }
}

#[test]
fn a_charter_for_the_engine_only_needs_nothing_of_workers() {
    let mut needs = needs_window(8192);
    needs.charters[0].kinds = Kinds::Engine;
    let mut h = Harness::with_needs(LIMITS, needs);
    let mut bounds = bounds_window(0);
    bounds.endpoints = Box::new([]);
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }).is_empty());
    assert_eq!(h.domain.workers(), 1);
}
#[test]
fn a_model_on_a_served_endpoint_is_admitted_by_any_name() {
    let mut needs = needs_window(8192);
    needs.charters[0].models[0].name = b"new-model".as_slice().into();
    let mut h = Harness::with_needs(LIMITS, needs.clone());
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }).is_empty());
    assert_eq!(h.domain.workers(), 1);
    assert_eq!(h.place(R1, A1, 1), C1);
    assert!(
        h.domain.probe(Kinds::Workers, 1, needs.charters[0].version, &needs.charters[0].models, &[], None).is_some()
    );
}
#[test]
fn the_engines_first_hello_is_checked_against_its_charters() {
    let mut needs = needs_window(8192);
    needs.charters[0].kinds = Kinds::Engine;
    let mut h = Harness::with_own_worker(Limits { engine_slots: 1, ..LIMITS }, needs);
    assert_eq!(
        &*h.step(Event::Hello { worker: OWN_POSITION, channel: ENGINE, hello: hello(bounds_window(4096)) }),
        &[Request::Refuse {
            channel: ENGINE,
            hello: Some(crate::HelloRefused {
                why: HelloRefusal::Agent { why: AgentShortfall::Window { charter: 1, model: 0 } },
                figures: Some(crate::Figures { required: 8192, offered: 4096 })
            })
        }]
    );
    assert_eq!(refusal(&h), HelloRefusal::Agent { why: AgentShortfall::Window { charter: 1, model: 0 } });
}
#[test]
fn a_second_hello_on_an_admitted_engine_channel_is_dropped() {
    let mut h = Harness::with_own_worker(Limits { engine_slots: 1, ..LIMITS }, fixtures::needs());
    for _ in 0_u32..2 {
        assert!(
            h.step(Event::Hello { worker: OWN_POSITION, channel: ENGINE, hello: hello(bounds_window(8192)) })
                .is_empty()
        );
    }
    assert!(h.domain.hello_refusals().is_empty());
    assert_eq!(h.domain.host_views().len(), 1);
}

fn refusal(h: &Harness) -> HelloRefusal {
    h.domain.hello_refusals().get(0).unwrap().why
}

#[test]
fn needs_at_their_byte_bound_construct_and_one_byte_past_is_refused() {
    let needs = needs_window(8192);
    let held = u64::try_from(size_of::<CharterNeeds>() + size_of::<ModelNeed>() + b"model".len()).unwrap();
    let limits = Limits { needs_bytes: held, ..LIMITS };
    assert_eq!(crate::needs_fit(&limits, 0, &needs), Ok(()));
    let domain = Domain::new(&limits, 0, needs.clone(), None);
    assert_eq!(domain.needs, needs);
    let limits = Limits { needs_bytes: held - 1, ..LIMITS };
    assert_eq!(crate::needs_fit(&limits, 0, &needs), Err(crate::NeedsPast { held, limit: held - 1 }));
    assert_eq!(crate::needs_fit(&limits, 1, &needs), Ok(()));
}

#[test]
fn a_worker_with_smaller_output_is_admitted_and_places_the_run() {
    let mut bounds = bounds_window(8192);
    bounds.endpoints[0].output = 1023;
    let needs = needs_window(8192);
    let version = needs.charters[0].version;
    assert_eq!(crate::shortfall(&needs, &bounds, HostKind::Worker), None);
    let mut h = Harness::with_needs(LIMITS, needs.clone());
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }).is_empty());
    assert_eq!(h.domain.workers(), 1);
    assert!(h.domain.standing_refusal(Kinds::Workers).is_none());
    assert_eq!(h.domain.probe(Kinds::Workers, 1, version, &needs.charters[0].models, &[], None).unwrap().channel, C1);
    // Rebuilding eligibility from the admitted hello must not bring back output as a condition.
    h.step(Event::Needs(needs));
    assert_eq!(h.domain.bounds_refusal(version, Kinds::Workers), None);
    assert_eq!(h.place(R1, A1, 1), C1);
}
#[test]
fn a_worker_with_fewer_turns_than_a_charter_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.turns = 7;
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Turns { charter: 1 } });
}
#[test]
fn a_worker_with_less_spend_than_the_deployment_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.spend = 99;
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Spend });
}
#[test]
fn a_worker_with_less_time_than_a_charter_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.time = Duration::from_secs(59);
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Time { charter: 1 } });
}
#[test]
fn a_worker_with_less_waiting_than_a_charter_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.waiting = Duration::from_secs(9);
    assert_eq!(
        rejected(needs_window(8192), bounds),
        HelloRefusal::Agent { why: AgentShortfall::Waiting { charter: 1 } }
    );
}
#[test]
fn a_worker_with_a_smaller_message_bound_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.message_bytes = 63;
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Message });
}
#[test]
fn a_worker_keeping_fewer_unacknowledged_turns_is_refused() {
    let mut bounds = bounds_window(8192);
    bounds.unacknowledged = 1;
    assert_eq!(rejected(needs_window(8192), bounds), HelloRefusal::Agent { why: AgentShortfall::Unacknowledged });
}
#[test]
fn a_smaller_alternative_names_its_position() {
    let mut needs = needs_window(8192);
    needs.charters[0].models = Box::new([
        needs.charters[0].models[0].clone(),
        ModelNeed { endpoint: 2, name: b"alternative".as_slice().into(), window: 8192, output: 1024 },
    ]);
    let mut bounds = bounds_window(8192);
    bounds.endpoints =
        Box::new([bounds.endpoints[0].clone(), EndpointBound { endpoint: 2, window: 4096, output: 1024 }]);
    assert_eq!(rejected(needs, bounds), HelloRefusal::Agent { why: AgentShortfall::Window { charter: 1, model: 1 } });
}

#[test]
fn each_per_charter_shortfall_names_the_second_applicable_charter() {
    let mut needs = needs_window(8192);
    let mut first = needs.charters[0].clone();
    first.version.charter = 17;
    first.turns = 7;
    first.time = Duration::from_secs(59);
    first.waiting = Duration::from_secs(9);
    first.change_reserve = Some(Duration::from_secs(6));
    let mut second = needs.charters[0].clone();
    second.version.charter = 73;
    second.change_reserve = Some(Duration::from_secs(5));
    let mut unrelated = second.clone();
    unrelated.version.charter = 99;
    unrelated.kinds = Kinds::Engine;
    unrelated.turns = 100;
    needs.charters = Box::new([unrelated, first, second]);

    let adequate = bounds_window(8192);
    assert_eq!(crate::shortfall(&needs, &adequate, HostKind::Worker), None);
    let mut h = Harness::with_needs(LIMITS, needs.clone());
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(adequate.clone()) }).is_empty());
    assert_eq!(h.domain.workers(), 1);
    for (bounds, expected) in [
        (Bounds { turns: 7, ..adequate.clone() }, AgentShortfall::Turns { charter: 73 }),
        (Bounds { time: Duration::from_secs(59), ..adequate.clone() }, AgentShortfall::Time { charter: 73 }),
        (Bounds { waiting: Duration::from_secs(9), ..adequate.clone() }, AgentShortfall::Waiting { charter: 73 }),
        (Bounds { checks: Duration::from_secs(6), ..adequate.clone() }, AgentShortfall::Checks { charter: 73 }),
    ] {
        assert_eq!(rejected(needs.clone(), bounds), HelloRefusal::Agent { why: expected });
    }
    // The canonical decision remains first-shortfall only when several bounds fail.
    let several = Bounds {
        turns: 7,
        time: Duration::from_secs(59),
        waiting: Duration::from_secs(9),
        checks: Duration::from_secs(6),
        message_bytes: 63,
        ..adequate
    };
    assert_eq!(rejected(needs, several), HelloRefusal::Agent { why: AgentShortfall::Turns { charter: 73 } });
}

#[test]
fn endpoint_evidence_is_admitted_once_for_workers_and_engine() {
    for (worker, channel) in [(0, C1), (OWN_POSITION, ENGINE)] {
        let mut limits = LIMITS;
        limits.engine_slots = 1;
        let mut h = Harness::with_own_worker(limits, needs_window(8192));
        assert_eq!(h.domain.program_endpoint(channel, 7), None);
        let mut bounds = bounds_window(8192);
        bounds.program_endpoints = endpoint_numbers(crate::PROGRAM_ENDPOINTS);
        h.step(Event::Hello { worker, channel, hello: hello(bounds) });
        assert_eq!(h.domain.program_endpoint(channel, 7), Some(true));
        assert_eq!(h.domain.program_endpoint(channel, crate::PROGRAM_ENDPOINTS), Some(false));
        h.step(Event::Hello { worker, channel, hello: hello(bounds_window(8192)) });
        assert_eq!(h.domain.program_endpoint(channel, 7), Some(true));
    }
}

#[test]
fn ambiguous_or_oversized_endpoint_metadata_is_never_retained() {
    let repeated: Box<[u32]> = Box::new([7, 7]);
    for endpoints in [repeated, endpoint_numbers(crate::PROGRAM_ENDPOINTS + 1)] {
        let mut h = Harness::with_needs(LIMITS, needs_window(8192));
        let mut bounds = bounds_window(8192);
        bounds.program_endpoints = endpoints;
        assert_eq!(
            &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds.clone()) }),
            &[Request::Refuse { channel: C1, hello: None }]
        );
        assert_eq!(h.domain.program_endpoint(C1, 7), None);
        assert_eq!(h.domain.workers(), 0);
    }
}

fn endpoint_numbers(count: u32) -> Box<[u32]> {
    let mut endpoints = List::with_capacity(count);
    for endpoint in 0..count {
        endpoints.push(endpoint).expect("bounded test endpoints");
    }
    endpoints.into_boxed()
}

#[test]
fn replacing_needs_keeps_running_attempts_and_rebuilds_placement_from_endpoints() {
    let mut h = Harness::with_needs(LIMITS, needs_window(4096));
    let mut bounds = bounds_window(8192);
    bounds.endpoints = Box::new([
        bounds.endpoints[0].clone(),
        EndpointBound { endpoint: 2, window: 8192, output: 1024 },
        EndpointBound { endpoint: 3, window: 8192, output: 1024 },
    ]);
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }).is_empty());
    assert_eq!(h.place(R1, A1, 1), C1);
    let before = h.domain.attempts.len();
    assert!(h.step(Event::Needs(needs_window(16384))).is_empty());
    assert_eq!(h.domain.workers(), 1);
    assert_eq!(h.domain.attempts.len(), before);
    let id = *h.domain.tokens.get(&C1).unwrap();
    assert_eq!(h.domain.channels.get(id).unwrap().evidence.endpoints.len(), 3, "every declared endpoint retained");
    assert!(!h.domain.channels.get(id).unwrap().eligible[0]);
    assert!(h.start(R2, A2, 2).is_empty());
    assert!(h.settle().is_empty(), "new work waits while needs exceed the hello");
    let mut needs = needs_window(4096);
    needs.charters[0].models[0].name = b"future".as_slice().into();
    needs.charters[0].models[0].endpoint = 2;
    assert!(h.step(Event::Needs(needs)).is_empty());
    assert!(h.domain.channels.get(id).unwrap().eligible[0], "evidence for a previously unused endpoint survives");
    assert!(!h.settle().is_empty(), "the waiting attempt can now be placed");
}

fn versioned_needs() -> Needs {
    let mut needs = needs_window(8192);
    let mut old = needs.charters[0].clone();
    old.kinds = Kinds::Engine;
    let mut newest = old.clone();
    newest.version.revision = 2;
    newest.kinds = Kinds::Workers;
    needs.charters = Box::new([old, newest]);
    needs
}

fn start_version(run: Token, attempt: Token, revision: u32) -> Event {
    Event::Start {
        reply_to: to(attempt),
        run,
        attempt,
        workstream: run.raw(),
        kinds: Kinds::Both,
        version: crate::Version { charter: 1, revision },
        placement: None,
        assignment: references(),
        grants: Box::new([]),
    }
}

#[test]
fn a_run_of_an_older_version_is_placed_by_its_own_needs() {
    let limits = Limits { engine_slots: 1, ..LIMITS };
    let mut h = Harness::with_versions(limits, 1, versioned_needs(), Some(OWN_POSITION + 1));
    let engine = ENGINE;
    assert!(
        h.step(Event::Hello { worker: OWN_POSITION, channel: engine, hello: hello(bounds_window(8192)) }).is_empty()
    );
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }).is_empty());
    for (run, attempt, revision, channel, kind) in
        [(R1, A1, 1, engine, HostKind::Engine), (R2, A2, 2, C1, HostKind::Worker)]
    {
        let version = crate::Version { charter: 1, revision };
        assert_eq!(
            h.domain.probe(Kinds::Both, 1, version, &[], &[], None),
            Some(crate::PlacementConstraint { channel, kind })
        );
        assert!(h.step(start_version(run, attempt, revision)).is_empty());
        let placed = h.settle();
        let [Request::Assign { channel: actual, run: assigned, .. }, Request::Placed { .. }] = &placed[..] else {
            panic!("placed: {placed:?}");
        };
        assert_eq!((*actual, *assigned), (channel, run));
    }
}

#[test]
fn a_dropped_version_leaves_the_table_and_live_attempts_keep_theirs() {
    let limits = Limits { engine_slots: 1, ..LIMITS };
    let mut h = Harness::with_versions(limits, 1, versioned_needs(), Some(OWN_POSITION + 1));
    let engine = ENGINE;
    h.step(Event::Hello { worker: OWN_POSITION, channel: engine, hello: hello(bounds_window(8192)) });
    h.step(start_version(R1, A1, 1));
    assert!(!h.settle().is_empty());
    let mut needs = versioned_needs();
    needs.charters = Box::new([needs.charters[1].clone()]);
    assert!(h.step(Event::Needs(needs)).is_empty());
    assert_eq!(h.domain.needs.charters.len(), 1);
    assert_eq!(h.domain.needs.charters[0].version, crate::Version { charter: 1, revision: 2 });
    let id = h.domain.names.get(&(R1, A1)).expect("live attempt");
    let crate::attempt::State::Claimed { claiming: crate::attempt::Claiming { version, .. }, .. } =
        &h.domain.attempts.get(*id).unwrap().state
    else {
        panic!("live attempt stays claimed");
    };
    assert_eq!(*version, crate::Version { charter: 1, revision: 1 });
    h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) });
    h.step(start_version(R2, A2, 2));
    let placed = h.settle();
    let [Request::Assign { channel, .. }, Request::Placed { .. }] = &placed[..] else {
        panic!("placed: {placed:?}");
    };
    assert_eq!(*channel, C1);
}

#[test]
fn probes_check_the_selected_versions_turn_time_and_waiting_bounds() {
    let mut old = needs_window(8192).charters[0].clone();
    let mut newest = old.clone();
    newest.version.revision = 2;
    for dimension in 0_u32..3 {
        old.turns = 8;
        old.time = Duration::from_secs(60);
        old.waiting = Duration::from_secs(10);
        let mut h = Harness::with_needs(LIMITS, Needs { charters: Box::new([old.clone()]), ..needs_window(8192) });
        h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) });
        match dimension {
            0 => newest.turns = 9,
            1 => newest.time = Duration::from_secs(61),
            2 => newest.waiting = Duration::from_secs(11),
            _ => unreachable!(),
        }
        h.step(Event::Needs(Needs { charters: Box::new([old.clone(), newest.clone()]), ..needs_window(8192) }));
        assert!(h.domain.probe(Kinds::Workers, 1, old.version, &[], &[], None).is_some());
        assert!(h.domain.probe(Kinds::Workers, 1, newest.version, &[], &[], None).is_none());
        newest = old.clone();
        newest.version.revision = 2;
    }
}

#[test]
fn a_queued_old_version_keeps_its_models_when_the_newest_changes() {
    let mut old = needs_window(8192).charters[0].clone();
    old.models[0].name = b"old".as_slice().into();
    let needs = Needs { charters: Box::new([old.clone()]), ..needs_window(8192) };
    let mut h = Harness::with_needs(LIMITS, needs);
    h.step(start_version(R1, A1, 1));
    assert!(h.settle().is_empty());
    let mut newest = old.clone();
    newest.version.revision = 2;
    newest.models[0].name = b"new".as_slice().into();
    newest.models[0].endpoint = 2;
    h.step(Event::Needs(Needs { charters: Box::new([old, newest]), ..needs_window(8192) }));
    let mut bounds = bounds_window(8192);
    bounds.endpoints[0].endpoint = 1;
    h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) });
    let placed = h.settle();
    let [Request::Assign { channel, run, .. }, Request::Placed { .. }] = &placed[..] else {
        panic!("placed: {placed:?}");
    };
    assert_eq!((*channel, *run), (C1, R1));
    h.step(start_version(R2, A2, 2));
    assert!(h.settle().is_empty(), "the old host cannot run the new version");
}

#[test]
fn a_refused_hello_says_why_and_what_each_side_holds() {
    let mut needs = needs_window(8192);
    needs.charters[0].change_reserve = Some(Duration::from_millis(4001));
    let adequate = Bounds { checks: Duration::from_millis(4001), ..bounds_window(8192) };
    for (bounds, why, required, offered) in [
        (
            Bounds {
                endpoints: Box::new([EndpointBound { window: 4096, ..adequate.endpoints[0].clone() }]),
                ..adequate.clone()
            },
            AgentShortfall::Window { charter: 1, model: 0 },
            8192,
            4096,
        ),
        (Bounds { turns: 7, ..adequate.clone() }, AgentShortfall::Turns { charter: 1 }, 8, 7),
        (
            Bounds { time: Duration::from_millis(59999), ..adequate.clone() },
            AgentShortfall::Time { charter: 1 },
            60000,
            59999,
        ),
        (
            Bounds { waiting: Duration::from_millis(9999), ..adequate.clone() },
            AgentShortfall::Waiting { charter: 1 },
            10000,
            9999,
        ),
        (
            Bounds { checks: Duration::from_millis(4002), ..adequate.clone() },
            AgentShortfall::Checks { charter: 1 },
            4001,
            4002,
        ),
        (Bounds { spend: 99, ..adequate.clone() }, AgentShortfall::Spend, 100, 99),
        (Bounds { message_bytes: 63, ..adequate.clone() }, AgentShortfall::Message, 64, 63),
        (Bounds { inbox: 3, ..adequate.clone() }, AgentShortfall::Inbox, 4, 3),
        (Bounds { unacknowledged: 1, ..adequate.clone() }, AgentShortfall::Unacknowledged, 2, 1),
    ] {
        assert_eq!(crate::shortfall(&needs, &bounds, HostKind::Worker), Some(why));
        let figures = crate::Figures { required, offered };
        assert_eq!(crate::figures(&needs, &bounds, HostKind::Worker, why), Some(figures));
        if why == (AgentShortfall::Checks { charter: 1 }) {
            assert!(offered > required);
        } else {
            assert!(offered < required);
        }
        let mut h = Harness::with_needs(LIMITS, needs.clone());
        assert_eq!(
            &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds.clone()) }),
            &[Request::Refuse {
                channel: C1,
                hello: Some(crate::HelloRefused {
                    why: HelloRefusal::Agent { why },
                    figures: Some(crate::Figures { required, offered }),
                })
            }],
            "{why:?}"
        );
        assert_eq!(h.domain.standing_refusal(Kinds::Workers).unwrap().1.figures, Some(figures));
        let mut admitted = Harness::with_needs(LIMITS, Needs { charters: Box::new([]), ..needs.clone() });
        admitted.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) });
        admitted.step(Event::Needs(needs.clone()));
        assert_eq!(
            admitted.domain.bounds_refusal(needs.charters[0].version, Kinds::Workers),
            Some(crate::BoundsRefusal { kind: HostKind::Worker, why: Some(why), figures: Some(figures) }),
            "{why:?}"
        );
    }
}

#[test]
fn a_bound_set_after_the_start_refuses_with_its_figures() {
    let mut h = Harness::with_needs(LIMITS, needs_window(8192));
    let mut needs = needs_window(8192);
    needs.charters[0].turns = 9;
    assert!(h.step(Event::Needs(needs)).is_empty());
    assert_eq!(
        &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }),
        &[Request::Refuse {
            channel: C1,
            hello: Some(crate::HelloRefused {
                why: HelloRefusal::Agent { why: AgentShortfall::Turns { charter: 1 } },
                figures: Some(crate::Figures { required: 9, offered: 8 }),
            })
        }]
    );
}

#[test]
fn a_model_the_agent_does_not_declare_has_no_figures() {
    let needs = needs_window(8192);
    let mut bounds = bounds_window(8192);
    bounds.endpoints = Box::new([]);
    for why in [
        AgentShortfall::Model { charter: 1, model: 0 },
        AgentShortfall::Window { charter: 1, model: 0 },
        AgentShortfall::Output { charter: 1, model: 0 },
    ] {
        assert_eq!(crate::figures(&needs, &bounds, HostKind::Worker, why), None);
    }
    let mut h = Harness::with_needs(LIMITS, needs);
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) }).is_empty());
}

#[test]
fn a_recorded_non_agent_refusal_has_no_figures() {
    let mut jobs = hello(bounds_window(8192));
    let job = jig_domain_link::JobBound {
        kind: jig_domain_link::JobKind(1),
        spec: 1,
        result: 1,
        deadline: Duration::from_secs(1),
    };
    jobs.jobs = Box::new([job, job]);
    let mut stop = hello(bounds_window(8192));
    stop.stop_bound = LIMITS.grace;
    for (mut h, hello, worker, channel, why) in [
        (Harness::new(LIMITS), jobs, 0, C1, HelloRefusal::JobKinds),
        (
            Harness::new(Limits { workers: 0, ..LIMITS }),
            hello(bounds_window(8192)),
            0,
            C1,
            HelloRefusal::Workers { limit: 0 },
        ),
        (
            Harness::new(LIMITS),
            hello(bounds_window(8192)),
            LIMITS.configured_workers,
            C1,
            HelloRefusal::Position { worker: LIMITS.configured_workers },
        ),
        (Harness::new(LIMITS), stop, 0, C1, HelloRefusal::StopBound { grace: LIMITS.grace }),
        (
            Harness::with_own_worker(LIMITS, fixtures::needs()),
            hello(bounds_window(8192)),
            OWN_POSITION,
            ENGINE,
            HelloRefusal::Position { worker: OWN_POSITION },
        ),
    ] {
        assert_eq!(
            &*h.step(Event::Hello { worker, channel, hello }),
            &[Request::Refuse { channel, hello: Some(crate::HelloRefused { why, figures: None }) }]
        );
        assert_eq!(refusal(&h), why);
    }
}

#[test]
fn a_refusal_with_no_reason_hands_up_none() {
    let mut malformed = bounds_window(8192);
    malformed.program_endpoints = Box::new([1, 1]);
    let mut h = Harness::with_needs(LIMITS, needs_window(8192));
    assert_eq!(
        &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(malformed) }),
        &[Request::Refuse { channel: C1, hello: None }]
    );
    assert!(h.domain.hello_refusals().is_empty());
    assert!(h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }).is_empty());
    let name = crate::SourceName::new(b"unexpected").unwrap();
    assert_eq!(
        &*h.step(Event::Logins {
            channel: C1,
            logins: Box::new([crate::Login { name, state: crate::LoginState::Usable, email: None }])
        }),
        &[Request::Refuse { channel: C1, hello: None }]
    );
    assert!(h.domain.hello_refusals().is_empty());
}

#[test]
fn a_refused_hello_uses_the_applicable_charter_versions_figures() {
    let mut needs = needs_window(8192);
    let mut engine = needs.charters[0].clone();
    engine.kinds = Kinds::Engine;
    engine.turns = 9;
    let mut worker = engine.clone();
    worker.version.revision = 2;
    worker.kinds = Kinds::Workers;
    worker.turns = 10;
    needs.charters = Box::new([engine, worker]);
    for (worker, channel, kind, required) in
        [(OWN_POSITION, ENGINE, HostKind::Engine, 9), (0, C1, HostKind::Worker, 10)]
    {
        let bounds = bounds_window(8192);
        let why = AgentShortfall::Turns { charter: 1 };
        assert_eq!(crate::shortfall(&needs, &bounds, kind), Some(why));
        let mut h = Harness::with_own_worker(Limits { engine_slots: 1, ..LIMITS }, needs.clone());
        assert_eq!(
            &*h.step(Event::Hello { worker, channel, hello: hello(bounds.clone()) }),
            &[Request::Refuse {
                channel,
                hello: Some(crate::HelloRefused {
                    why: HelloRefusal::Agent { why },
                    figures: Some(crate::Figures { required, offered: 8 }),
                })
            }],
            "{kind:?}"
        );
    }
}

#[test]
fn a_refused_hello_uses_the_first_short_versions_figures() {
    let mut needs = needs_window(8192);
    let first = needs.charters[0].clone();
    let mut second = first.clone();
    second.version.revision = 2;
    second.turns = 10;
    needs.charters = Box::new([first, second]);
    let mut h = Harness::with_needs(LIMITS, needs);
    assert_eq!(
        &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds_window(8192)) }),
        &[Request::Refuse {
            channel: C1,
            hello: Some(crate::HelloRefused {
                why: HelloRefusal::Agent { why: AgentShortfall::Turns { charter: 1 } },
                figures: Some(crate::Figures { required: 10, offered: 8 }),
            })
        }]
    );
}

#[test]
fn evidence_keeps_every_endpoint_a_hello_declared() {
    let mut h = Harness::with_needs(LIMITS, needs_window(8192));
    let mut bounds = bounds_window(8192);
    bounds.endpoints = endpoint_bounds(crate::CATALOGUE_MODELS);
    let expected = bounds.clone();
    h.step(Event::Hello { worker: 0, channel: C1, hello: hello(bounds) });
    let id = *h.domain.tokens.get(&C1).unwrap();
    assert_eq!(h.domain.channels.get(id).unwrap().evidence, expected);
    let mut oversized = expected;
    oversized.endpoints = endpoint_bounds(crate::CATALOGUE_MODELS.checked_add(1).expect("one past endpoint cap"));
    let mut h = Harness::with_needs(LIMITS, needs_window(8192));
    assert_eq!(
        &*h.step(Event::Hello { worker: 0, channel: C1, hello: hello(oversized) }),
        &[Request::Refuse { channel: C1, hello: None }]
    );
    assert_eq!(h.domain.workers(), 0);
}

fn endpoint_bounds(count: u32) -> Box<[EndpointBound]> {
    let mut endpoints = List::with_capacity(count);
    for endpoint in 0..count {
        endpoints.push(EndpointBound { endpoint, window: 8192, output: 1024 }).expect("bounded test endpoints");
    }
    endpoints.into_boxed()
}

#[test]
#[expect(clippy::too_many_lines, reason = "the multi-host rules share one table and harness")]
fn bounds_refusals_read_every_allowed_hosts_best_offer() {
    const NEED_TURNS: u32 = 100_000;
    const SMALL_TURNS: u32 = 800;
    const LARGER_TURNS: u32 = 1_000;
    const RESERVE: Duration = Duration::from_secs(5 * 60);
    let small = Bounds { turns: SMALL_TURNS, ..bounds_window(8192) };
    let larger = Bounds { turns: LARGER_TURNS, ..small.clone() };
    let fitting = Bounds { turns: NEED_TURNS, ..small.clone() };
    let mut turns = needs_window(8192);
    turns.charters[0].turns = NEED_TURNS;
    let mut checks = needs_window(8192);
    checks.charters[0].change_reserve = Some(RESERVE);
    let mut mixed = turns.clone();
    mixed.charters[0].time = Duration::from_secs(120);
    let turn_refusal = |offered| {
        Some(crate::BoundsRefusal {
            kind: HostKind::Worker,
            why: Some(AgentShortfall::Turns { charter: 1 }),
            figures: Some(crate::Figures { required: u64::from(NEED_TURNS), offered }),
        })
    };
    for (name, hosts, needs, kinds, version, expected) in [
        (
            "one short worker",
            Box::<[_]>::from([(C1, small.clone(), false)]),
            turns.clone(),
            Kinds::Workers,
            1,
            turn_refusal(800),
        ),
        (
            "largest offer",
            Box::<[_]>::from([(C1, small.clone(), false), (C2, larger, false)]),
            turns.clone(),
            Kinds::Workers,
            1,
            turn_refusal(1000),
        ),
        (
            "one fits",
            Box::<[_]>::from([(C1, small.clone(), false), (C2, fitting.clone(), false)]),
            turns.clone(),
            Kinds::Workers,
            1,
            None,
        ),
        (
            "draining fits",
            Box::<[_]>::from([(C1, small.clone(), false), (C2, fitting.clone(), true)]),
            turns.clone(),
            Kinds::Workers,
            1,
            turn_refusal(800),
        ),
        (
            "least checks timeout",
            Box::<[_]>::from([
                (C1, Bounds { checks: Duration::from_secs(10 * 60), ..small.clone() }, false),
                (C2, Bounds { checks: Duration::from_secs(8 * 60), ..small.clone() }, false),
            ]),
            checks,
            Kinds::Workers,
            1,
            Some(crate::BoundsRefusal {
                kind: HostKind::Worker,
                why: Some(AgentShortfall::Checks { charter: 1 }),
                figures: Some(crate::Figures { required: 300_000, offered: 480_000 }),
            }),
        ),
        (
            "different short bounds",
            Box::<[_]>::from([
                (C1, Bounds { time: Duration::from_secs(120), ..small.clone() }, false),
                (C2, fitting.clone(), false),
            ]),
            mixed,
            Kinds::Workers,
            1,
            Some(crate::BoundsRefusal { kind: HostKind::Worker, why: None, figures: None }),
        ),
        ("no host", Box::<[_]>::from([]), turns.clone(), Kinds::Workers, 1, None),
        (
            "disallowed engine",
            Box::<[_]>::from([(C1, small.clone(), false), (ENGINE, fitting.clone(), false)]),
            turns.clone(),
            Kinds::Workers,
            1,
            turn_refusal(800),
        ),
        (
            "allowed fitting engine",
            Box::<[_]>::from([(C1, small.clone(), false), (ENGINE, fitting.clone(), false)]),
            turns.clone(),
            Kinds::Both,
            1,
            None,
        ),
        (
            "engine alone",
            Box::<[_]>::from([(ENGINE, small.clone(), false)]),
            turns.clone(),
            Kinds::Engine,
            1,
            Some(crate::BoundsRefusal {
                kind: HostKind::Engine,
                why: Some(AgentShortfall::Turns { charter: 1 }),
                figures: Some(crate::Figures { required: 100_000, offered: 800 }),
            }),
        ),
        (
            "worker preferred",
            Box::<[_]>::from([(C1, small.clone(), false), (ENGINE, small.clone(), false)]),
            turns.clone(),
            Kinds::Both,
            1,
            turn_refusal(800),
        ),
        ("unconfigured version", Box::<[_]>::from([(C1, small, false)]), turns.clone(), Kinds::Workers, 2, None),
    ] {
        let limits = Limits { engine_slots: 1, ..LIMITS };
        let mut h = Harness::with_own_worker(limits, Needs { charters: Box::new([]), ..needs.clone() });
        for (channel, bounds, draining) in hosts {
            let worker = if channel == ENGINE { OWN_POSITION } else { u32::from(channel == C2) };
            h.step(Event::Hello { worker, channel, hello: hello(bounds) });
            if draining {
                let id = *h.domain.tokens.get(&channel).unwrap();
                h.domain.channels.get_mut(id).unwrap().draining = true;
            }
        }
        h.step(Event::Needs(needs));
        assert_eq!(
            h.domain.bounds_refusal(crate::Version { charter: 1, revision: version }, kinds),
            expected,
            "{name}"
        );
    }
}
