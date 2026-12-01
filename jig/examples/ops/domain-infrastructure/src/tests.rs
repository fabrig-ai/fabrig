use alloc::boxed::Box;
use skein_lib::{Env, Queue, Time, Token, Wall};

use super::*;

fn limits() -> Limits {
    Limits {
        vocabulary: Vocabulary::reference(),
        services: 4,
        environments: 4,
        pools: 2,
        tasks: 4,
        procedures: 4,
        staged: 4,
        proposals: 4,
        effects: 4,
        made: 4,
        resources_per_task: 4,
        name_bytes: 64,
        max_attempts: 3,
        retry_after_seconds: 30,
    }
}

fn service() -> Service {
    Service::new(Box::from(*b"production"), Box::from(*b"checkout"))
}
fn environment() -> Environment {
    Environment::new(Box::from(*b"staging"), Box::from(*b"payments"))
}
fn key() -> Key {
    Key::procedure([1; 16], 7, 3)
}

fn event(domain: &mut Domain, seconds: u64, input: Event) -> Queue<Request> {
    let wall = seconds.checked_mul(1_000_000_000).expect("world time fits");
    let env = Env { now: Time::from_nanos(seconds), wall: Wall::from_nanos(wall), limits: limits() };
    let mut out = Queue::uncapped();
    step_system(domain, &env, input, &mut out);
    out
}

#[test]
fn infrastructure_classes_entrances_by_the_work_they_owe() {
    use jig_domain_contract::{Ask, Class, Released, lifecycle};

    let cases = [
        (Event::System(SystemEvent::ServiceDrift { service: service() }), Class::New),
        (Event::System(SystemEvent::EnvironmentDrift { environment: environment() }), Class::New),
        (Event::System(SystemEvent::Applied { key: key(), attempt: 1, result: ApplyResult::Made }), Class::Taken),
        (
            Event::Describe { token: Token::new(1), effect: Effect::Restart { service: service(), operation: 9 } },
            Class::New,
        ),
        (Event::Ask(Ask::Lifecycle(lifecycle::Ask::CatchUp)), Class::Taken),
        (Event::Released(Released::Make { entry: 1 }), Class::Taken),
    ];
    for (event, expected) in cases {
        assert_eq!(class(&event), expected, "{event:?}");
    }
}

#[test]
fn infrastructure_declares_its_hold_and_effect_kinds_for_each_backend() {
    use effects::{EffectForm, EffectKind, Recovery};
    use jig_domain_contract::{Connector, Declaration, effects, resources};
    use resources::{ResourceKind, Rule, Taken};

    let vocabulary = Vocabulary {
        service_hold: 11,
        environment_hold: 12,
        pool_slot_hold: 13,
        restart_effect: 21,
        scale_effect: 22,
        rollback_effect: 23,
        create_environment_effect: 24,
        tear_down_effect: 25,
        ..Vocabulary::reference()
    };
    for (backend, restart) in
        [(Backend::OperationIds, Recovery::Keyed), (Backend::NoOperationIds, Recovery::Unrecoverable)]
    {
        assert_eq!(
            declaration(Connector(6), backend, &vocabulary),
            Declaration {
                connector: Connector(6),
                resources: Box::new([
                    ResourceKind { kind: 11, hold: Rule::Exclusive { taken: Taken::Waits } },
                    ResourceKind { kind: 12, hold: Rule::Exclusive { taken: Taken::Waits } },
                    ResourceKind { kind: 13, hold: Rule::Pooled { taken: Taken::Waits } },
                ]),
                effects: Box::new([
                    EffectKind {
                        kind: 21,
                        form: EffectForm::Transition,
                        recovery: restart,
                        waits_for_dependencies: true
                    },
                    EffectKind {
                        kind: 22,
                        form: EffectForm::Set,
                        recovery: Recovery::Conditional,
                        waits_for_dependencies: true
                    },
                    EffectKind {
                        kind: 23,
                        form: EffectForm::Transition,
                        recovery: Recovery::Conditional,
                        waits_for_dependencies: true
                    },
                    EffectKind {
                        kind: 24,
                        form: EffectForm::Creation,
                        recovery: Recovery::Keyed,
                        waits_for_dependencies: true
                    },
                    EffectKind {
                        kind: 25,
                        form: EffectForm::Transition,
                        recovery: Recovery::Conditional,
                        waits_for_dependencies: true
                    },
                ]),
                projects_goals: false,
                plans: false,
                settings_revisions: false,
                judges_entrances: false,
                held_keys: 0,
            },
            "{backend:?}",
        );
    }
}

#[test]
fn effect_descriptions_name_instance_resources_price_and_state() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    let effect = Effect::CreateEnvironment { environment: environment(), until: 100, price: 50 };
    let mut out = event(&mut domain, 1, Event::Describe { token: Token::new(1), effect });
    assert_eq!(
        out.pop(),
        Some(Request::Described {
            token: Token::new(1),
            description: Description {
                kind: 4,
                resources: Box::from([
                    Resource::Environment(environment()),
                    Resource::Pool(Pool(Box::from(*b"staging")))
                ]),
                condition: false,
                price: Some(50),
                state: 100,
            }
        })
    );
    let mut no_ids = Domain::new(Backend::NoOperationIds, &limits());
    let mut restart = event(
        &mut no_ids,
        1,
        Event::Describe { token: Token::new(2), effect: Effect::Restart { service: service(), operation: 9 } },
    );
    assert_eq!(
        restart.pop(),
        Some(Request::Described {
            token: Token::new(2),
            description: Description {
                kind: 1,
                resources: Box::from([Resource::Service(service())]),
                condition: false,
                price: None,
                state: 9,
            }
        })
    );
}

#[test]
fn effect_kinds_declare_policy_for_each_backend() {
    let vocabulary = Vocabulary::reference();
    for (backend, restart_recovery) in
        [(Backend::OperationIds, Recovery::Keyed), (Backend::NoOperationIds, Recovery::Unrecoverable)]
    {
        assert_eq!(
            effect_kinds(&vocabulary, backend).as_ref(),
            &[
                EffectKind {
                    kind: 1,
                    form: Form::Transition,
                    recovery: restart_recovery,
                    waits_for_dependencies: true
                },
                EffectKind { kind: 2, form: Form::Set, recovery: Recovery::Conditional, waits_for_dependencies: true },
                EffectKind {
                    kind: 3,
                    form: Form::Transition,
                    recovery: Recovery::Conditional,
                    waits_for_dependencies: true
                },
                EffectKind { kind: 4, form: Form::Creation, recovery: Recovery::Keyed, waits_for_dependencies: true },
                EffectKind {
                    kind: 5,
                    form: Form::Transition,
                    recovery: Recovery::Conditional,
                    waits_for_dependencies: true
                },
            ],
            "{backend:?}",
        );
    }
}

#[test]
fn a_service_is_exclusive_and_a_pool_slot_waits() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    let mut named = event(
        &mut domain,
        1,
        Event::Names {
            project: 1,
            task: 7,
            resources: Box::from([Resource::Service(service()), Resource::Pool(Pool(Box::from(*b"staging")))]),
        },
    );
    assert_eq!(
        named.pop(),
        Some(Request::Save {
            record: Record::Rely {
                project: 1,
                task: 7,
                resources: Box::from([
                    Named {
                        role: ResourceRole::Owned,
                        resource: Resource::Service(service()),
                        hold: Hold::ExclusiveWait
                    },
                    Named {
                        role: ResourceRole::Owned,
                        resource: Resource::Pool(Pool(Box::from(*b"staging"))),
                        hold: Hold::PooledWait
                    },
                ])
            }
        })
    );
    assert_eq!(
        named.pop(),
        Some(Request::Named {
            project: 1,
            task: 7,
            resources: Box::from([
                Named { role: ResourceRole::Owned, resource: Resource::Service(service()), hold: Hold::ExclusiveWait },
                Named {
                    role: ResourceRole::Owned,
                    resource: Resource::Pool(Pool(Box::from(*b"staging"))),
                    hold: Hold::PooledWait
                },
            ])
        })
    );
}

#[test]
fn an_uncertain_restart_without_ids_is_held_and_not_resent() {
    let mut domain = Domain::new(Backend::NoOperationIds, &limits());
    let token = Token::new(1);
    event(&mut domain, 1, Event::Describe { token, effect: Effect::Restart { service: service(), operation: 9 } });
    event(&mut domain, 1, Event::Keep { project: Some(1), entry: 3, token, key: key() });
    event(&mut domain, 1, Event::Make { key: key() });
    let mut uncertain = event(
        &mut domain,
        1,
        Event::System(SystemEvent::Applied { key: key(), attempt: 1, result: ApplyResult::Uncertain }),
    );
    assert_eq!(
        uncertain.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key: key(),
                effect: Effect::Restart { service: service(), operation: 9 },
                attempt: 1,
                deadline: 31,
                phase: Phase::Held,
            })
        })
    );
    assert_eq!(uncertain.pop(), Some(Request::Outcome { entry: 3, key: key(), outcome: Outcome::Uncertain }));
    let mut restarted = event(&mut domain, 31, Event::Restart);
    assert_eq!(restarted.pop(), Some(Request::Restarted { stage: RestartStage::Outbox }));
    assert!(restarted.is_empty(), "held restart is not retried");
}

#[test]
fn a_procedure_waits_for_current_facts_and_never_asks_for_two_effects() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    let procedure = Procedure::Remediate { service: service(), operation: 9, deadline: 100 };
    event(
        &mut domain,
        1,
        Event::StartProcedure {
            chat: None,
            pending: Box::new([]),
            added: Box::new([]),
            task: 7,
            project: 1,
            procedure,
        },
    );
    let mut first = event(&mut domain, 1, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    assert_eq!(first.pop(), Some(Request::System(SystemRequest::Service { service: service() })));
    let fact = ServiceFact { version: Box::from(*b"v1"), replicas: 2, healthy: false, revision: 1, observed: 1 };
    event(&mut domain, 1, Event::System(SystemEvent::Service { service: service(), fact, other_hand: false }));
    let effect = event(&mut domain, 1, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    assert_eq!(effect.len(), 2);
    let repeated = event(&mut domain, 1, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    assert_eq!(repeated.len(), 1);
    let mut second = repeated;
    assert_eq!(second.pop(), Some(Request::Step { task: 7, decision: StepDecision::Wait { until: 100 } }));
}

fn pending_restart() -> Domain {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    event(
        &mut domain,
        1,
        Event::StartProcedure {
            chat: None,
            pending: Box::new([]),
            added: Box::new([]),
            task: 7,
            project: 1,
            procedure: Procedure::Remediate { service: service(), operation: 9, deadline: 100 },
        },
    );
    event(
        &mut domain,
        1,
        Event::System(SystemEvent::Service {
            service: service(),
            fact: ServiceFact { version: Box::from(*b"v1"), replicas: 2, healthy: false, revision: 1, observed: 1 },
            other_hand: false,
        }),
    );
    event(&mut domain, 1, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    event(
        &mut domain,
        1,
        Event::Describe { token: Token::new(1), effect: Effect::Restart { service: service(), operation: 9 } },
    );
    event(&mut domain, 1, Event::KeepProposal { token: Token::new(1), number: 3, task: 7 });
    domain
}

fn healthy_by_hand(domain: &mut Domain) -> Queue<Request> {
    let mut settled = event(
        domain,
        2,
        Event::System(SystemEvent::Service {
            service: service(),
            fact: ServiceFact { version: Box::from(*b"v1"), replicas: 2, healthy: true, revision: 2, observed: 2 },
            other_hand: true,
        }),
    );
    let mut news = event(domain, 2, Event::System(SystemEvent::ServiceDrift { service: service() }));
    while let Some(request) = news.pop() {
        settled.push(request);
    }
    settled
}

#[test]
fn an_unmade_pending_restart_reads_healthy_without_suppressing_other_drift() {
    let mut domain = pending_restart();
    event(&mut domain, 1, Event::Names { task: 8, project: 1, resources: Box::from([Resource::Service(service())]) });
    let mut refreshed = healthy_by_hand(&mut domain);
    let mut pending_drift = false;
    let mut other_drift = false;
    let mut observed = false;
    let mut changed = false;
    while let Some(request) = refreshed.pop() {
        match request {
            Request::Drift { task, resource } => {
                assert_eq!(resource, Resource::Service(service()));
                pending_drift |= task == 7;
                other_drift |= task == 8;
            }
            Request::Save { record: Record::Drift(account) } => {
                assert_eq!(account.resource, Resource::Service(service()));
                assert_eq!(account.kind, DriftKind::Changed);
                observed = true;
            }
            Request::Changed { resource } => {
                assert_eq!(resource, Resource::Service(service()));
                changed = true;
            }
            Request::Document { .. }
            | Request::ReadAnswered { .. }
            | Request::Marked { .. }
            | Request::ApplicationDone { .. }
            | Request::ApplicationBusy { .. }
            | Request::Closed { .. }
            | Request::Released { .. }
            | Request::Restarted { .. }
            | Request::Named { .. }
            | Request::Slots { .. }
            | Request::Wake { .. }
            | Request::Described { .. }
            | Request::Close { .. }
            | Request::Refused { .. }
            | Request::Make { .. }
            | Request::Outcome { .. }
            | Request::Step { .. }
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::System(_) => {}
        }
    }
    assert!(!pending_drift && other_drift && observed && changed);
    assert!(domain.effects.is_empty(), "a kept proposal has no permission or outbox");
    let mut finished = event(&mut domain, 2, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    assert_eq!(finished.pop(), Some(Request::Erase { key: RecordKey::Procedure(7) }));
    assert_eq!(
        finished.pop(),
        Some(Request::Step {
            task: 7,
            decision: StepDecision::FinishReport {
                words: Box::from(*b"Service is already healthy; finished without restarting it."),
            },
        })
    );
    assert!(finished.is_empty());

    let mut written = pending_restart();
    event(
        &mut written,
        1,
        Event::Restore {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key: key(),
                effect: Effect::Restart { service: service(), operation: 9 },
                attempt: 0,
                deadline: 1,
                phase: Phase::Kept,
            }),
        },
    );
    let mut requests = healthy_by_hand(&mut written);
    let mut held = false;
    while let Some(request) = requests.pop() {
        held |= request == Request::Drift { task: 7, resource: Resource::Service(service()) };
    }
    assert!(held, "an admitted write retains ordinary drift behavior");

    let mut no_proposal = pending_restart();
    event(&mut no_proposal, 1, Event::DropProposal { number: 3 });
    let mut requests = healthy_by_hand(&mut no_proposal);
    let mut held = false;
    while let Some(request) = requests.pop() {
        held |= request == Request::Drift { task: 7, resource: Resource::Service(service()) };
    }
    assert!(held, "the exception requires the genuine pending proposal");
    let mut finished = event(&mut no_proposal, 2, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
    assert_eq!(finished.pop(), Some(Request::Erase { key: RecordKey::Procedure(7) }));
    assert_eq!(finished.pop(), Some(Request::Step { task: 7, decision: StepDecision::Finish }));
}

#[test]
fn a_committed_person_retry_opens_restart_but_waits_for_the_old_deadline() {
    let mut domain = Domain::new(Backend::NoOperationIds, &limits());
    let row = Entry {
        project: Some(1),
        number: 1,
        key: key(),
        effect: Effect::Restart { service: service(), operation: 9 },
        attempt: 1,
        deadline: 30,
        phase: Phase::Held,
    };
    assert!(event(&mut domain, 2, Event::Restore { record: Record::Outbox(row) }).is_empty());
    let mut choice = event(&mut domain, 2, Event::ResolveEntry { entry: 1, repeat: true });
    let Some(Request::Save { record: Record::Outbox(row) }) = choice.pop() else {
        panic!("retry choice saved");
    };
    assert_eq!(row.deadline, 30);
    assert_eq!(row.attempt, 1);
    assert_eq!(row.phase, Phase::Kept);
    assert!(choice.is_empty());
    let mut late = event(
        &mut domain,
        3,
        Event::System(SystemEvent::Applied { key: key(), attempt: 1, result: ApplyResult::Made }),
    );
    assert_eq!(late.pop(), Some(Request::Erase { key: RecordKey::Outbox(key()) }));
    assert_eq!(late.pop(), Some(Request::Outcome { entry: 1, key: key(), outcome: Outcome::Made }));
    let mut restored = Domain::new(Backend::NoOperationIds, &limits());
    event(&mut restored, 3, Event::Restore { record: Record::Outbox(row) });
    let mut restart = event(&mut restored, 3, Event::Restart);
    assert_eq!(restart.pop(), Some(Request::Make { key: key() }));
    assert_eq!(restart.pop(), Some(Request::Restarted { stage: RestartStage::Outbox }));
    assert!(event(&mut restored, 3, Event::Make { key: key() }).is_empty());
    let mut out = Queue::uncapped();
    fire_system(
        &mut restored,
        &Env { now: Time::ZERO, wall: Wall::from_nanos(30_000_000_000), limits: limits() },
        &mut out,
    );
    let Some(Request::Save { record: Record::Outbox(row) }) = out.pop() else {
        panic!("new attempt saved before write");
    };
    assert_eq!(row.attempt, 2);
    let Some(Request::System(SystemRequest::Apply { attempt, .. })) = out.pop() else {
        panic!("new attempt released");
    };
    assert_eq!(attempt, 2);
}

#[test]
fn environment_document_supplies_the_request_revision_without_creating_an_end_or_rewriting_the_lease() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    let environment = environment();
    let fact = EnvironmentFact { created_by: key(), ready_at: 2, until: 1000, price: 50 };
    let _out = event(
        &mut domain,
        1,
        Event::Restore { record: Record::Made { environment: environment.clone(), key: key(), project: Some(3) } },
    );
    domain.environments.insert(environment.clone(), Some(fact)).expect("bounded observed environment");
    let token = Token::new(21);
    let _out = event(
        &mut domain,
        1,
        Event::DocumentPrepare {
            token,
            subject: ClientSubject::Environment { project: 3, environment: environment.clone() },
        },
    );
    let mut out = event(
        &mut domain,
        1,
        Event::Document { watcher: Token::new(22), scope: ClientScope::Project(3), subject: token, party: 7 },
    );
    let Some(Request::Document {
        document: Ok(ClientDocument::Environment { environment: supplied, fact: supplied_fact, end_revision, end, .. }),
        ..
    }) = out.pop()
    else {
        panic!("actual environment document")
    };
    assert_eq!(supplied, environment);
    assert_eq!(supplied_fact, fact);
    assert_eq!(end_revision, 0);
    assert_eq!(end, None);
    let owner = Token::new(23);
    let _out = event(
        &mut domain,
        1,
        Event::ApplicationPrepare {
            owner,
            value: ApplicationRequest { environment: environment.clone(), revision: end_revision, until: 2000 },
        },
    );
    let _out = event(
        &mut domain,
        1,
        Event::Application {
            request: Token::new(24),
            token: Token::new(25),
            owner,
            person: 7,
            project: 3,
            role: 1,
            retention: skein_lib::Duration::from_secs(60),
        },
    );
    assert_eq!(
        domain.application_outcome(Token::new(25)),
        Some(ApplicationOutcome::MovedEnd {
            environment: environment.clone(),
            now: EnvironmentEnd { revision: 1, until: 2000 }
        })
    );
    let mut out = event(
        &mut domain,
        1,
        Event::Document { watcher: Token::new(22), scope: ClientScope::Project(3), subject: token, party: 7 },
    );
    let Some(Request::Document {
        document: Ok(ClientDocument::Environment { fact: supplied_fact, end_revision, end, .. }),
        ..
    }) = out.pop()
    else {
        panic!("current actual environment document")
    };
    assert_eq!(supplied_fact, fact, "desired end does not rewrite the observed backend lease");
    assert_eq!(end_revision, 1);
    assert_eq!(end, Some(EnvironmentEnd { revision: 1, until: 2000 }));
}

#[test]
fn provision_wakes_at_supplied_readiness_and_keeps_deadline_and_holding_behavior() {
    for deadline in [4, 10] {
        let mut domain = Domain::new(Backend::OperationIds, &limits());
        event(
            &mut domain,
            0,
            Event::StartProcedure {
                chat: None,
                pending: Box::new([]),
                added: Box::new([]),
                task: 7,
                project: 1,
                procedure: Procedure::Provision { environment: environment(), until: 100, price: 50, deadline },
            },
        );
        let fact = Some(EnvironmentFact { created_by: key(), ready_at: 5, until: 100, price: 50 });
        event(
            &mut domain,
            0,
            Event::System(SystemEvent::Environment { environment: environment(), fact, other_hand: false }),
        );
        let mut out = event(&mut domain, 0, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
        let mut decisions = skein_lib::List::with_capacity(out.len());
        while let Some(request) = out.pop() {
            if let Request::Step { task: 7, decision } = request {
                decisions.push(decision).expect("decisions came from this queue");
            }
        }
        assert_eq!(decisions.as_slice(), &[StepDecision::Wait { until: deadline.min(5) }]);
        assert_eq!(next_deadline(&domain), Some(Time::from_nanos(5_000_000_000)));
        assert_restored_provision_timer(&domain, fact);
        for seconds in [4, 5] {
            let env = Env {
                now: Time::from_nanos(seconds * 1_000_000_000),
                wall: Wall::from_nanos(seconds * 1_000_000_000),
                limits: limits(),
            };
            let mut timer = Queue::uncapped();
            fire_system(&mut domain, &env, &mut timer);
            if seconds == 4 {
                assert!(timer.is_empty());
            } else {
                assert_eq!(timer.pop(), Some(Request::Wake { task: 7 }));
                assert!(timer.is_empty(), "a timed wake is neither a write nor a fact change");
            }
        }
        let mut unchanged = event(
            &mut domain,
            3,
            Event::System(SystemEvent::Environment { environment: environment(), fact, other_hand: false }),
        );
        while let Some(request) = unchanged.pop() {
            if let Request::Changed { .. } = request {
                panic!("readiness is a time condition, not a manufactured fact change");
            }
        }
        let mut out = event(&mut domain, 5, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
        let mut decisions = skein_lib::List::with_capacity(out.len());
        while let Some(request) = out.pop() {
            if let Request::Step { task: 7, decision } = request {
                decisions.push(decision).expect("decisions came from this queue");
            }
        }
        assert_eq!(
            decisions.as_slice(),
            &[if deadline == 4 { StepDecision::Hold { reason: 2 } } else { StepDecision::Finish }]
        );
        assert_eq!(next_deadline(&domain), None);
        let mut repeated = event(&mut domain, 6, Event::Procedure { task: 7, signal: ProcedureSignal::Step });
        while let Some(request) = repeated.pop() {
            if let Request::Step { .. } = request {
                panic!("Holding or Held remains settled");
            }
        }
    }
}

fn assert_restored_provision_timer(domain: &Domain, fact: Option<EnvironmentFact>) {
    let mut restored = Domain::new(Backend::OperationIds, &limits());
    let state = domain.procedures.get(&7).expect("the waiting state was supplied for saving").clone();
    event(&mut restored, 3, Event::Restore { record: Record::Procedure(state) });
    event(&mut restored, 3, Event::ReadAfresh);
    event(
        &mut restored,
        3,
        Event::System(SystemEvent::Environment { environment: environment(), fact, other_hand: false }),
    );
    assert_eq!(next_deadline(&restored), Some(Time::from_nanos(5_000_000_000)));
    let env = Env { now: Time::from_nanos(5_000_000_000), wall: Wall::from_nanos(5_000_000_000), limits: limits() };
    let mut out = Queue::uncapped();
    fire_system(&mut restored, &env, &mut out);
    assert_eq!(out.pop(), Some(Request::Wake { task: 7 }));
    assert!(out.is_empty(), "restoring a time condition makes no effect and invents no fact change");
}

#[test]
fn restored_resource_reports_keep_owner_roles_holds_and_task_scopes_during_read_afresh() {
    let first: Box<[Named]> = Box::from([
        Named { resource: Resource::Service(service()), role: ResourceRole::Owned, hold: Hold::ExclusiveWait },
        Named {
            resource: Resource::Pool(Pool(Box::from(*b"staging"))),
            role: ResourceRole::Participant,
            hold: Hold::PooledWait,
        },
    ]);
    let second: Box<[Named]> =
        Box::from([Named { resource: Resource::Service(service()), role: ResourceRole::Context, hold: Hold::None }]);
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    assert!(
        event(
            &mut domain,
            1,
            Event::Restore { record: Record::Rely { task: 7, project: 1, resources: first.clone() } }
        )
        .is_empty()
    );
    assert!(
        event(
            &mut domain,
            1,
            Event::Restore { record: Record::Rely { task: 8, project: 2, resources: second.clone() } }
        )
        .is_empty()
    );
    let mut out = event(&mut domain, 2, Event::ReadAfresh);
    assert_eq!(out.pop(), Some(Request::Named { task: 7, project: 1, resources: first }));
    assert_eq!(out.pop(), Some(Request::Named { task: 8, project: 2, resources: second }));
    let mut reads = 0_u32;
    while let Some(request) = out.pop() {
        match request {
            Request::System(SystemRequest::Service { service: got }) => {
                assert_eq!(got, service());
                reads += 1;
            }
            Request::System(SystemRequest::Pool { pool }) => {
                assert_eq!(pool, Pool(Box::from(*b"staging")));
                reads += 1;
            }
            other @ (Request::Document { .. }
            | Request::ReadAnswered { .. }
            | Request::Marked { .. }
            | Request::ApplicationDone { .. }
            | Request::ApplicationBusy { .. }
            | Request::Closed { .. }
            | Request::Released { .. }
            | Request::Restarted { .. }
            | Request::Named { .. }
            | Request::Slots { .. }
            | Request::Drift { .. }
            | Request::Wake { .. }
            | Request::Changed { .. }
            | Request::Described { .. }
            | Request::Close { .. }
            | Request::Refused { .. }
            | Request::Make { .. }
            | Request::Outcome { .. }
            | Request::Step { .. }
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::System(_)) => {
                panic!("restoration supplies facts and fresh reads, not new writes or effects: {other:?}");
            }
        }
    }
    assert_eq!(reads, 2, "the shared service has one actual fresh read");
}

#[test]
fn restored_effect_timers_wait_for_read_afresh() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    event(
        &mut domain,
        2,
        Event::Restore {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key: key(),
                effect: Effect::Restart { service: service(), operation: 9 },
                attempt: 1,
                deadline: 1,
                phase: Phase::Uncertain,
            }),
        },
    );
    let env = Env { now: Time::from_nanos(2_000_000_000), wall: Wall::from_nanos(2_000_000_000), limits: limits() };
    let mut out = Queue::uncapped();
    fire_system(&mut domain, &env, &mut out);
    assert!(out.is_empty(), "no system lookup before the scripted post-mark step");
    assert_eq!(next_deadline(&domain), None);
    event(&mut domain, 2, Event::ReadAfresh);
    fire_system(&mut domain, &env, &mut out);
    let Some(Request::System(SystemRequest::Look { .. })) = out.pop() else {
        panic!("system lookup resumes after read afresh");
    };
}

#[test]
fn valid_refuses_each_unrepresentable_limit() {
    let base = limits();
    assert!(valid(&base));
    for (condition, invalid) in [
        ("positive name bytes", Limits { name_bytes: 0, ..base }),
        ("positive attempts", Limits { max_attempts: 0, ..base }),
        ("positive retry", Limits { retry_after_seconds: 0, ..base }),
        ("closing task and procedure count", Limits { tasks: u32::MAX, resources_per_task: 0, ..base }),
        ("closing effect count", Limits { effects: u32::MAX, ..base }),
        ("resource product", Limits { resources_per_task: u32::MAX, ..base }),
        ("procedure refresh count", Limits { tasks: 1, resources_per_task: u32::MAX, ..base }),
        ("environment refresh count", Limits { environments: u32::MAX, ..base }),
        ("creation refresh and drift count", Limits { made: u32::MAX, ..base }),
    ] {
        assert!(!valid(&invalid), "{condition}");
    }
}

#[test]
fn validity_does_not_price_retained_heap() {
    let limits = Limits { services: u32::MAX, name_bytes: u32::MAX, ..limits() };
    assert!(valid(&limits));
}

const RELIANT_TASK: u64 = 7;
const FRESH_SECONDS: u64 = 30;

fn settle_service(domain: &mut Domain, revision: u64, other_hand: bool) -> Queue<Request> {
    event(
        domain,
        FRESH_SECONDS,
        Event::System(SystemEvent::Service {
            service: service(),
            fact: ServiceFact {
                version: b"v1".as_slice().into(),
                replicas: 2,
                healthy: true,
                revision,
                observed: FRESH_SECONDS,
            },
            other_hand,
        }),
    )
}

fn service_news(domain: &mut Domain) -> Queue<Request> {
    event(domain, FRESH_SECONDS, Event::System(SystemEvent::ServiceDrift { service: service() }))
}

fn service_fixture() -> Domain {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    event(
        &mut domain,
        FRESH_SECONDS,
        Event::Names { project: 1, task: RELIANT_TASK, resources: Box::new([Resource::Service(service())]) },
    );
    settle_service(&mut domain, 1, false);
    event(
        &mut domain,
        FRESH_SECONDS,
        Event::Restore {
            record: Record::Procedure(ProcedureState {
                chat: None,
                task: RELIANT_TASK,
                procedure: Procedure::Scale { service: service(), replicas: 3, deadline: 100 },
                phase: ProcedurePhase::ReadingFacts,
            }),
        },
    );
    domain
}

fn assert_drift(mut news: Queue<Request>, resource: Resource, kind: Option<DriftKind>) {
    if let Some(kind) = kind {
        assert_eq!(
            news.pop(),
            Some(Request::Save {
                record: Record::Drift(DriftAccount {
                    resource: resource.clone(),
                    kind,
                    at: Wall::from_nanos(FRESH_SECONDS * 1_000_000_000),
                    by: None,
                })
            })
        );
    }
    assert_eq!(news.pop(), Some(Request::Drift { task: RELIANT_TASK, resource }));
    assert!(news.is_empty());
}

#[test]
fn a_service_fact_readies_the_scale_reader_and_only_news_reports_drift() {
    let mut domain = service_fixture();
    let resource = Resource::Service(service());
    let mut settled = settle_service(&mut domain, 2, true);
    let Some(Request::Save { record: Record::Procedure(state) }) = settled.pop() else {
        panic!("scale reader advances")
    };
    assert_eq!(state.phase, ProcedurePhase::FactsReady);
    assert_eq!(settled.pop(), Some(Request::Changed { resource: resource.clone() }));
    assert!(settled.is_empty(), "settlement reports no drift");
    assert_drift(service_news(&mut domain), resource, Some(DriftKind::Changed));
}

#[test]
fn deferred_service_drift_rechecks_the_kept_revision() {
    for other_hand in [true, false] {
        let mut domain = service_fixture();
        settle_service(&mut domain, 2, true);
        settle_service(&mut domain, 1, other_hand);
        assert!(service_news(&mut domain).is_empty(), "revision returned to the first baseline");
    }
}

#[test]
fn an_own_hand_service_fact_does_not_clear_pending_drift() {
    let mut domain = service_fixture();
    settle_service(&mut domain, 2, true);
    settle_service(&mut domain, 3, false);
    assert_drift(service_news(&mut domain), Resource::Service(service()), Some(DriftKind::Changed));
    assert!(service_news(&mut domain).is_empty());
}

#[test]
fn an_own_hand_service_fact_does_not_set_drift() {
    let mut domain = service_fixture();
    settle_service(&mut domain, 2, false);
    assert!(service_news(&mut domain).is_empty());
}

#[expect(clippy::option_option, reason = "fixtures cover missing rows, cached absence and cached presence")]
fn environment_fixture(prior: Option<Option<EnvironmentFact>>) -> Domain {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    event(
        &mut domain,
        FRESH_SECONDS,
        Event::Names { project: 1, task: RELIANT_TASK, resources: Box::new([Resource::Environment(environment())]) },
    );
    event(
        &mut domain,
        FRESH_SECONDS,
        Event::Restore { record: Record::Made { environment: environment(), key: key(), project: Some(1) } },
    );
    if let Some(fact) = prior {
        settle_environment(&mut domain, fact, false);
    }
    domain
}

fn settle_environment(domain: &mut Domain, fact: Option<EnvironmentFact>, other_hand: bool) -> Queue<Request> {
    event(
        domain,
        FRESH_SECONDS,
        Event::System(SystemEvent::Environment { environment: environment(), fact, other_hand }),
    )
}

fn environment_news(domain: &mut Domain) -> Queue<Request> {
    event(domain, FRESH_SECONDS, Event::System(SystemEvent::EnvironmentDrift { environment: environment() }))
}

fn present_environment() -> EnvironmentFact {
    EnvironmentFact { created_by: key(), ready_at: 0, until: 100, price: 20 }
}

#[test]
fn an_environment_absence_is_kept_before_its_news_reports_drift() {
    let resource = Resource::Environment(environment());
    for (prior, account) in [
        (None, Some(DriftKind::Deleted)),
        (Some(None), None),
        (Some(Some(present_environment())), Some(DriftKind::Deleted)),
    ] {
        let mut domain = environment_fixture(prior);
        let mut settled = settle_environment(&mut domain, None, true);
        assert_eq!(domain.environments.get(&environment()), Some(&None));
        if prior != Some(None) {
            assert_eq!(settled.pop(), Some(Request::Changed { resource: resource.clone() }));
        }
        assert!(settled.is_empty(), "settlement reports no drift");
        assert!(settle_environment(&mut domain, None, true).is_empty());
        assert_drift(environment_news(&mut domain), resource.clone(), account);
        assert!(environment_news(&mut domain).is_empty());
    }
}

#[test]
fn repeated_environment_absence_still_notifies_reliant_tasks() {
    let mut domain = environment_fixture(Some(Some(present_environment())));
    let resource = Resource::Environment(environment());
    settle_environment(&mut domain, None, true);
    assert_drift(environment_news(&mut domain), resource.clone(), Some(DriftKind::Deleted));
    assert!(settle_environment(&mut domain, None, true).is_empty());
    assert_drift(environment_news(&mut domain), resource, None);
}

#[test]
fn deferred_environment_drift_rechecks_kept_absence() {
    let mut domain = environment_fixture(Some(Some(present_environment())));
    settle_environment(&mut domain, None, true);
    settle_environment(&mut domain, Some(present_environment()), false);
    assert!(environment_news(&mut domain).is_empty());
}

#[test]
fn only_another_hands_absence_can_set_environment_drift() {
    let mut absent = environment_fixture(None);
    settle_environment(&mut absent, None, false);
    assert!(environment_news(&mut absent).is_empty(), "an own-hand absence is not drift");

    let mut present = environment_fixture(Some(Some(present_environment())));
    settle_environment(&mut present, Some(present_environment()), true);
    assert!(environment_news(&mut present).is_empty(), "a present environment is not drift");
    settle_environment(&mut present, Some(present_environment()), true);
    settle_environment(&mut present, None, false);
    assert!(environment_news(&mut present).is_empty(), "the presence did not leave a pending baseline");
}

fn environment_spec() -> Spec {
    Spec {
        parameters: Box::new([
            Parameter::Bytes { name: 1, value: Box::from(*b"staging") },
            Parameter::Bytes { name: 2, value: Box::from(*b"payments") },
            Parameter::Number { name: 3, value: 604_800 },
            Parameter::Number { name: 4, value: 40 },
            Parameter::Number { name: 5, value: 7200 },
        ]),
    }
}

#[test]
fn provision_preserves_opaque_environment_parameters_and_distinct_pool_hold() {
    let vocabulary = Vocabulary::reference();
    let mut spec = environment_spec();
    assert_eq!(
        procedure(&vocabulary, PROVISION_CODE, &spec, [1; 16]),
        Some(Procedure::Provision { environment: environment(), until: 604_800, price: 40, deadline: 7200 })
    );
    assert_eq!(
        holdings(&vocabulary, 2, Executor::Procedure { connector: 2, code: PROVISION_CODE }, &spec),
        Some(Box::from([
            Holding::Write { resource: Resource::Environment(environment()), kind: 2 },
            Holding::Slot { pool: Pool(environment().pool), kind: 3 },
        ]))
    );
    assert_eq!(
        hold_kinds(&vocabulary).as_ref(),
        &[
            Kind { kind: 1, hold: Hold::ExclusiveWait },
            Kind { kind: 2, hold: Hold::ExclusiveWait },
            Kind { kind: 3, hold: Hold::PooledWait },
        ]
    );
    spec.parameters = spec.parameters[..4].into();
    assert_eq!(procedure(&vocabulary, PROVISION_CODE, &spec, [1; 16]), None, "missing deadline");
    spec.parameters[1] = Parameter::Number { name: 2, value: 99 };
    assert_eq!(
        holdings(&vocabulary, 2, Executor::Procedure { connector: 2, code: PROVISION_CODE }, &spec),
        None,
        "numeric identities cannot replace names"
    );
}

#[test]
fn adding_provision_preserves_scale_and_remediate_codes_and_service_hold() {
    let vocabulary = Vocabulary::reference();
    let mut spec = environment_spec();
    spec.parameters = spec.parameters[..4].into();
    let service = Service::new(environment().pool, environment().name);
    assert_eq!(
        procedure(&vocabulary, 1, &spec, [1; 16]),
        Some(Procedure::Scale { service: service.clone(), replicas: 604_800, deadline: 40 })
    );
    assert_eq!(
        procedure(&vocabulary, 2, &spec, [1; 16]),
        Some(Procedure::Remediate { service: service.clone(), operation: 604_800, deadline: 40 })
    );
    for code in [1, 2] {
        assert_eq!(
            holdings(&vocabulary, 2, Executor::Procedure { connector: 2, code }, &spec),
            Some(Box::from([Holding::Write { resource: Resource::Service(service.clone()), kind: 1 }]))
        );
    }
    assert_eq!(procedure(&vocabulary, 99, &spec, [1; 16]), None);
}

#[test]
fn spec_hold_and_effect_identifiers_come_from_configuration() {
    let mut vocabulary = Vocabulary::reference();
    vocabulary.environment_until_parameter = 13;
    vocabulary.environment_hold = 12;
    vocabulary.pool_slot_hold = 13;
    vocabulary.restart_effect = 11;
    let mut spec = environment_spec();
    assert_eq!(procedure(&vocabulary, PROVISION_CODE, &spec, [1; 16]), None);
    spec.parameters[2] = Parameter::Number { name: 13, value: 604_800 };
    assert!(procedure(&vocabulary, PROVISION_CODE, &spec, [1; 16]).is_some());
    let held = holdings(&vocabulary, 2, Executor::Procedure { connector: 2, code: PROVISION_CODE }, &spec).unwrap();
    assert_eq!(held[0], Holding::Write { resource: Resource::Environment(environment()), kind: 12 });
    assert_eq!(held[1], Holding::Slot { pool: Pool(environment().pool), kind: 13 });
    assert_eq!(domain::describe(&Effect::Restart { service: service(), operation: 1 }, &vocabulary).kind, 11);
}

#[test]
fn observed_service_changes_wake_only_this_connectors_readers() {
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    event(
        &mut domain,
        1,
        Event::StartProcedure {
            task: 7,
            project: 1,
            chat: None,
            pending: Box::new([]),
            added: Box::new([]),
            procedure: Procedure::Remediate { service: service(), operation: 9, deadline: 100 },
        },
    );
    let target = service();
    let mut out =
        event(&mut domain, 1, Event::ObservedServiceChanged { environment: target.environment, name: target.name });
    assert_eq!(out.pop(), Some(Request::Wake { task: 7 }));
    assert!(out.is_empty());
    assert!(
        event(
            &mut domain,
            1,
            Event::ObservedServiceChanged { environment: Box::from(*b"other"), name: Box::from(*b"service") }
        )
        .is_empty()
    );
}

#[test]
fn outbox_outcomes_select_the_owning_procedures_input() {
    for (outcome, signal) in [
        (Outcome::Made, ProcedureSignal::EffectMade),
        (Outcome::Failed, ProcedureSignal::EffectFailed),
        (Outcome::Skipped, ProcedureSignal::EffectFailed),
        (Outcome::Uncertain, ProcedureSignal::Step),
    ] {
        assert_eq!(procedure_outcome(key(), outcome), Some(Event::Procedure { task: 7, signal }));
    }
    let call = Key { origin: Purpose::Call { attempt: 1, completion: 1, position: 0 }, ..key() };
    assert_eq!(procedure_outcome(call, Outcome::Made), None);
}

fn port_event(domain: &mut Domain, input: Event) -> Queue<Out> {
    let env = Env { now: Time::from_nanos(0), wall: Wall::from_nanos(0), limits: limits() };
    let mut out = Queue::uncapped();
    step(domain, &env, input, &mut out);
    out
}

#[test]
fn the_port_describes_its_prepared_effect_and_makes_only_the_released_entry() {
    use jig_domain_contract::{self as jig, effects};
    let number = jig::Connector(2);
    let mut domain = Domain::new(Backend::OperationIds, &limits()).with_contract(
        number,
        [1; 16],
        Box::new([]),
        skein_lib::Duration::from_secs(1),
    );
    let owner = Token::new(19);
    let effect = Effect::Restart { service: service(), operation: 123 };
    assert!(port_event(&mut domain, Event::StageEffect { owner, effect: effect.clone() }).is_empty());
    let mut refused =
        port_event(&mut domain, Event::Ask(jig::Ask::Effects(effects::Ask::Describe { owner: Token::new(20) })));
    let Some(Out::Up(jig::Up::Effects(effects::Up::Refused { owner: refused_owner }))) = refused.pop() else {
        panic!("an unknown owner must be refused");
    };
    assert_eq!(refused_owner, Token::new(20));
    assert!(refused.is_empty());
    let mut described = port_event(&mut domain, Event::Ask(jig::Ask::Effects(effects::Ask::Describe { owner })));
    let Some(Out::Up(jig::Up::Effects(effects::Up::Described { owner: answered, description }))) = described.pop()
    else {
        panic!("expected the connector's synchronous description");
    };
    assert_eq!((answered, description.connector, description.purpose), (owner, number.0, 123));
    assert_eq!(description.effect.name.segments, Resource::Service(service()).segments());
    assert!(described.is_empty());
    let key = effects::EffectKey {
        deployment: [1; 16],
        task: 7,
        origin: effects::EffectPurpose::Procedure { purpose: 123 },
        purpose: 123,
    };
    let mut kept = port_event(
        &mut domain,
        Event::Ask(jig::Ask::Effects(effects::Ask::Keep {
            owner,
            entry: 3,
            task: 7,
            key,
            project: Some(9),
            roster: None,
        })),
    );
    let Some(Out::Write(Write::Save { record: Record::Outbox(entry) })) = kept.pop() else {
        panic!("Keep saves the outbox entry")
    };
    assert_eq!(entry.project, Some(9));
    assert_eq!(entry.effect, effect);
    for item in &kept {
        if let Out::Held(Held::System(_)) = item {
            panic!("Keep cannot send an effect to the system");
        }
    }
    assert!(port_event(&mut domain, Event::Released(jig::Released::Make { entry: 4 })).is_empty());
    let mut made = port_event(&mut domain, Event::Released(jig::Released::Make { entry: 3 }));
    let Some(Out::Write(Write::Save { record: Record::Outbox(entry) })) = made.pop() else {
        panic!("Make saves the attempt")
    };
    assert_eq!((entry.number, entry.phase), (3, Phase::Sent));
    let Some(Out::Held(Held::System(SystemRequest::Apply { key, effect: sent, .. }))) = made.pop() else {
        panic!("Make sends the typed effect")
    };
    assert_eq!(key.task, 7);
    assert_eq!(sent, effect);
    assert!(made.is_empty());
}

#[test]
fn the_port_acknowledges_a_project_release() {
    use jig_domain_contract::{self as jig, lifecycle};
    let mut domain = Domain::new(Backend::OperationIds, &limits());
    let mut out =
        port_event(&mut domain, Event::Ask(jig::Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project: 17 })));
    let Some(Out::Up(jig::Up::Lifecycle(lifecycle::Up::Released { project }))) = out.pop() else {
        panic!("expected the connector's release acknowledgement");
    };
    assert_eq!(project, 17);
    assert!(out.is_empty());
}

#[test]
fn the_port_settles_only_the_close_named_by_the_durable_answer() {
    use jig_domain_contract::{self as jig, ops};
    let mut domain = Domain::new(Backend::OperationIds, &limits()).with_contract(
        jig::Connector(2),
        [1; 16],
        Box::from(*b"environment torn down"),
        skein_lib::Duration::from_secs(2),
    );
    let key = [9; 16];
    assert!(
        port_event(&mut domain, Event::Restore { record: Record::Closing { key, project: 8, chat: 14 } }).is_empty()
    );
    let mut sent = port_event(&mut domain, Event::SendCloses);
    let Some(Out::Up(jig::Up::Act { act, carried: None })) = sent.pop() else { panic!("expected a keyed act") };
    assert_eq!(
        *act,
        ops::Act::one(
            ops::Actor::Deployment { connector: jig::Connector(2), key, reply: None },
            jig::requests::ApplicationScope::Project(8),
            ops::Op::Close {
                task: 14,
                grace: Some(skein_lib::Duration::from_secs(2)),
                reason: Box::from(*b"environment torn down"),
            },
        )
    );
    assert!(sent.is_empty());
    let outcome = ops::Outcome::Compound { project: 8, operations: 3, first_message: 41 };
    assert!(
        port_event(&mut domain, Event::Released(jig::Released::Answered { key: [8; 16], outcome: outcome.clone() }))
            .is_empty()
    );
    let mut settled = port_event(&mut domain, Event::Released(jig::Released::Answered { key, outcome }));
    let Some(Out::Write(Write::Erase { key: RecordKey::Closing(removed) })) = settled.pop() else {
        panic!("the named retained close must be erased");
    };
    assert_eq!(removed, key);
    assert!(settled.is_empty());
    assert!(port_event(&mut domain, Event::SendCloses).is_empty());
}
