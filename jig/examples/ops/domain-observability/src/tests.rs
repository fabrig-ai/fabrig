use alloc::boxed::Box;
use skein_lib::{Env, Queue, Time, Token, Wall};

use super::*;
use crate::triage::watch_result;

const SAMPLES_PER_SERVICE: usize = 8;

fn limits() -> Limits {
    Limits {
        vocabulary: Vocabulary::reference(),
        services: 4,
        subscriptions: 8,
        watches: 2,
        staged: 2,
        effects: 2,
        judges: 4,
        reads: 2,
        subscribers_per_alert: 8,
        samples_per_service: u32::try_from(SAMPLES_PER_SERVICE).expect("sample count fits"),
        services_per_watch: 2,
        alerts_per_batch: 4,
        name_bytes: 32,
        answer_bytes: 64,
        max_attempts: 3,
        retry_after_seconds: 30,
    }
}

fn service() -> Service {
    Service::new(Box::from(*b"prod"), Box::from(*b"checkout"))
}

fn event(domain: &mut Domain, seconds: u64, input: Event) -> Queue<Request> {
    let wall = seconds.checked_mul(1_000_000_000).expect("world clock fits");
    let env = Env { now: Time::from_nanos(seconds), wall: Wall::from_nanos(wall), limits: limits() };
    let mut out = Queue::uncapped();
    step_system(domain, &env, input, &mut out);
    out
}

fn observe(domain: &mut Domain, seconds: u64, fact: Fact) -> Queue<Request> {
    let mut out = event(domain, seconds, Event::System(SystemEvent::Fact { service: service(), fact }));
    let mut news = event(domain, seconds, Event::System(SystemEvent::HealthChanged { service: service() }));
    while let Some(request) = news.pop() {
        out.push(request);
    }
    out
}

fn fact(at: u64, load: u8) -> Fact {
    Fact {
        observed: at,
        healthy_replicas: 2,
        errors: 0,
        error_rate_percent: 0,
        load_percent: load,
        load: Box::from([LoadPoint { at: 0, percent: 10 }, LoadPoint { at, percent: load }]),
    }
}

#[test]
fn observability_classes_entrances_by_the_work_they_owe() {
    use jig_domain_contract::{Ask, Class, lifecycle};

    let token = Token::new(1);
    let alert = Alert { number: 12, service: service(), severity: 3 };
    let cases = [
        (Event::System(SystemEvent::Alert { alert: alert.clone(), own: false }), Class::New),
        (Event::System(SystemEvent::Alert { alert, own: true }), Class::Taken),
        (Event::System(SystemEvent::HealthChanged { service: service() }), Class::New),
        (Event::System(SystemEvent::Found { key: Key::procedure([1; 16], 1, 2), found: true }), Class::Taken),
        (Event::Subscribe { task: 1, topic: Topic::Alerts(service()), wake_at: 5, keep_at: 1 }, Class::New),
        (Event::Ask(Ask::Lifecycle(lifecycle::Ask::CatchUp)), Class::Taken),
        (Event::Read { token, read: logs(16) }, Class::Taken),
        (Event::StagedRead { token, read: logs(16) }, Class::Taken),
    ];
    for (event, expected) in cases {
        assert_eq!(class(&event), expected, "{event:?}");
    }
}

#[test]
fn observability_declares_one_keyed_silence_kind() {
    use jig_domain_contract::{Connector, Declaration, effects};

    let vocabulary = Vocabulary { silence_effect: 17, ..Vocabulary::reference() };
    assert_eq!(
        declaration(Connector(9), &vocabulary),
        Declaration {
            connector: Connector(9),
            resources: Box::new([]),
            effects: Box::new([effects::EffectKind {
                kind: 17,
                form: effects::EffectForm::Set,
                recovery: effects::Recovery::Keyed,
                waits_for_dependencies: false,
            }]),
            projects_goals: false,
            plans: false,
            settings_revisions: false,
            judges_entrances: false,
            held_keys: 0,
        },
    );
}

#[test]
fn a_fresh_observed_verdict_uses_this_connectors_facts() {
    let mut domain = Domain::new(&limits());
    let token = Token::new(1);
    let mut judged = event(
        &mut domain,
        30,
        Event::Judge { token, requirement: Requirement::HealthyReplicaElsewhere, service: service(), freshness: 60 },
    );
    assert_eq!(judged.pop(), Some(Request::Verdict { token, verdict: Verdict::Wait }));
    assert_eq!(judged.pop(), Some(Request::System(SystemRequest::Facts { service: service() })));
    let mut fresh = observe(&mut domain, 30, fact(30, 20));
    assert_eq!(fresh.pop(), Some(Request::Changed { service: service() }));
    assert_eq!(fresh.pop(), Some(Request::Verdict { token, verdict: Verdict::Met { observed: 30 } }));
    let mut load = event(
        &mut domain,
        30,
        Event::Judge {
            token: Token::new(2),
            requirement: Requirement::LoadBelow { percent: 40, for_seconds: 30 },
            service: service(),
            freshness: 60,
        },
    );
    assert_eq!(load.pop(), Some(Request::Verdict { token: Token::new(2), verdict: Verdict::Met { observed: 30 } }));
}

#[test]
fn a_watch_emits_one_triage_per_committed_batch() {
    let mut domain = Domain::new(&limits());
    let mut started =
        event(&mut domain, 1, Event::StartWatch { project: 1, task: 7, services: Box::from([service()]), template: 3 });
    assert_eq!(
        started.pop(),
        Some(Request::Save {
            record: Record::Subscription {
                topic: Topic::Alerts(service()),
                task: 7,
                subscription: 7,
                wake_at: 1,
                keep_at: 0
            }
        })
    );
    assert_eq!(
        started.pop(),
        Some(Request::Save {
            record: Record::Watch(Watch {
                project: 1,
                task: 7,
                services: Box::from([service()]),
                template: 3,
                last_batch: None,
                pending: Box::new([])
            })
        })
    );
    assert_eq!(started.pop(), Some(Request::WatchInterest { task: 7, subscription: 7, topic: 7 }));
    assert!(started.is_empty());
    assert!(
        event(&mut domain, 2, Event::StartWatch { project: 1, task: 7, services: Box::from([service()]), template: 3 })
            .is_empty()
    );
    let wake = || Event::WakeWatch { task: 7, batch: 99, alerts: Box::from([1, 2]) };
    let mut first = event(&mut domain, 2, wake());
    assert_eq!(
        first.pop(),
        Some(Request::Save {
            record: Record::Watch(Watch {
                project: 1,
                task: 7,
                services: Box::from([service()]),
                template: 3,
                last_batch: Some(99),
                pending: Box::new([]),
            })
        })
    );
    assert_eq!(
        first.pop(),
        Some(Request::Triage { watch: 7, template: 3, batch: 99, alerts: Box::from([1, 2]), delegate: Box::new([]) })
    );
    assert!(event(&mut domain, 2, wake()).is_empty(), "same batch makes no second task");
}

#[test]
fn a_silence_is_saved_before_its_system_call_and_found_after_uncertainty() {
    let mut domain = Domain::new(&limits());
    let token = Token::new(5);
    let key = Key::procedure([1; 16], 7, 3);
    let effect = Effect { rule: Box::from(*b"checkout-errors"), until: 100 };
    let mut described = event(&mut domain, 1, Event::Describe { token, effect: effect.clone() });
    assert_eq!(described.pop(), Some(Request::Described { token, effect: effect.clone() }));
    let mut kept = event(&mut domain, 1, Event::Keep { project: Some(1), entry: 3, token, key });
    assert_eq!(
        kept.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: effect.clone(),
                attempt: 0,
                deadline: 0,
                phase: Phase::Kept
            })
        })
    );
    assert_eq!(kept.pop(), Some(Request::Make { key }));
    let mut made = event(&mut domain, 1, Event::Make { key });
    assert_eq!(
        made.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: effect.clone(),
                attempt: 1,
                deadline: 31,
                phase: Phase::Sent
            })
        })
    );
    assert_eq!(made.pop(), Some(Request::System(SystemRequest::Silence { key, attempt: 1, effect: effect.clone() })));
    let mut uncertain =
        event(&mut domain, 1, Event::System(SystemEvent::Applied { key, attempt: 1, outcome: Outcome::Uncertain }));
    assert_eq!(
        uncertain.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: effect.clone(),
                attempt: 1,
                deadline: 31,
                phase: Phase::Uncertain
            })
        })
    );
    assert_eq!(uncertain.pop(), Some(Request::System(SystemRequest::FindSilence { key, rule: effect.rule })));
    let mut found = event(&mut domain, 1, Event::System(SystemEvent::Found { key, found: true }));
    assert_eq!(found.pop(), Some(Request::Erase { key: RecordKey::Outbox(key) }));
    assert_eq!(found.pop(), Some(Request::Outcome { entry: 3, key, outcome: Outcome::Made }));
}

#[test]
fn an_uncertain_silence_waits_for_its_durable_deadline_before_retry() {
    let mut domain = Domain::new(&limits());
    let token = Token::new(5);
    let key = Key::procedure([1; 16], 7, 3);
    let effect = Effect { rule: Box::from(*b"checkout-errors"), until: 100 };
    event(&mut domain, 1, Event::Describe { token, effect: effect.clone() });
    event(&mut domain, 1, Event::Keep { project: Some(1), entry: 3, token, key });
    event(&mut domain, 1, Event::Make { key });
    event(&mut domain, 1, Event::System(SystemEvent::Applied { key, attempt: 1, outcome: Outcome::Uncertain }));
    assert_eq!(next_deadline(&domain), Some(Time::from_nanos(31_000_000_000)));
    let mut early = event(&mut domain, 2, Event::System(SystemEvent::Found { key, found: false }));
    assert_eq!(
        early.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: effect.clone(),
                attempt: 1,
                deadline: 31,
                phase: Phase::Uncertain,
            })
        })
    );
    assert!(early.is_empty(), "no retry before the deadline");
    let env = Env { now: Time::from_nanos(31), wall: Wall::from_nanos(31_000_000_000), limits: limits() };
    let mut due = Queue::uncapped();
    fire_system(&mut domain, &env, &mut due);
    assert_eq!(due.pop(), Some(Request::System(SystemRequest::FindSilence { key, rule: effect.rule.clone() })));
    let mut after = event(&mut domain, 31, Event::System(SystemEvent::Found { key, found: false }));
    assert_eq!(
        after.pop(),
        Some(Request::Save {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: effect.clone(),
                attempt: 1,
                deadline: 31,
                phase: Phase::Kept
            })
        })
    );
    assert_eq!(after.pop(), Some(Request::Make { key }));
    event(&mut domain, 31, Event::Make { key });
    let mut late =
        event(&mut domain, 31, Event::System(SystemEvent::Applied { key, attempt: 1, outcome: Outcome::Made }));
    assert_eq!(late.pop(), Some(Request::Erase { key: RecordKey::Outbox(key) }));
    assert_eq!(late.pop(), Some(Request::Outcome { entry: 3, key, outcome: Outcome::Made }));
}

#[test]
fn sustained_load_needs_a_whole_window_and_a_low_starting_sample() {
    let mut domain = Domain::new(&limits());
    observe(&mut domain, 10, fact(10, 10));
    let judge = || Event::Judge {
        token: Token::new(1),
        requirement: Requirement::LoadBelow { percent: 40, for_seconds: 30 },
        service: service(),
        freshness: 60,
    };
    assert_eq!(
        event(&mut domain, 10, judge()).pop(),
        Some(Request::Verdict { token: Token::new(1), verdict: Verdict::Wait })
    );
    let facts = Fact {
        load: Box::from([
            LoadPoint { at: 0, percent: 95 },
            LoadPoint { at: 20, percent: 10 },
            LoadPoint { at: 40, percent: 10 },
        ]),
        ..fact(40, 10)
    };
    observe(&mut domain, 40, facts);
    assert_eq!(
        event(&mut domain, 40, judge()).pop(),
        Some(Request::Verdict { token: Token::new(1), verdict: Verdict::Wait })
    );
}

#[test]
fn a_service_document_uses_the_projects_owned_watch_not_the_clients_claim() {
    let mut domain = Domain::new(&limits());
    event(&mut domain, 1, Event::StartWatch { project: 1, task: 7, services: Box::from([service()]), template: 3 });
    observe(&mut domain, 1, fact(1, 20));
    let read = Token::new(100);
    event(
        &mut domain,
        1,
        Event::DocumentPrepare { token: read, subject: ClientSubject::Service { project: 2, service: service() } },
    );
    let mut unknown = event(&mut domain, 1, Event::ReadDocument { scope: ClientScope::Project(2), read, party: 7 });
    assert_eq!(unknown.pop(), Some(Request::ReadAnswered { read, answer: Err(DocumentMissing::Unknown) }));
    assert!(unknown.is_empty());
    event(
        &mut domain,
        1,
        Event::DocumentPrepare { token: read, subject: ClientSubject::Service { project: 1, service: service() } },
    );
    let mut known = event(&mut domain, 1, Event::ReadDocument { scope: ClientScope::Project(1), read, party: 7 });
    assert_eq!(
        known.pop(),
        Some(Request::ReadAnswered {
            read,
            answer: Ok(ClientDocument::Service { service: service(), fact: fact(1, 20) })
        })
    );
    assert!(known.is_empty());
}

fn incident_owner() -> Domain {
    let mut domain = Domain::with_templates(
        &limits(),
        Box::new([TriageTemplate { number: 3, delegate: Box::from(&b"triage"[..]) }]),
    )
    .with_leads(&limits(), Box::new([LeadTemplate { number: 3, delegate: Box::from(&b"lead"[..]) }]));
    event(&mut domain, 1, Event::StartWatch { task: 7, project: 1, services: Box::new([service()]), template: 3 });
    event(
        &mut domain,
        1,
        Event::System(SystemEvent::Alert { own: false, alert: Alert { number: 12, service: service(), severity: 3 } }),
    );
    let requested = event(
        &mut domain,
        1,
        Event::WatchStep { task: 7, step: 1, batch: 10, messages: Box::new([WatchMessage::News]) },
    );
    assert!(has_request(&requested, ExpectedRequest::Triage));
    event(&mut domain, 1, Event::ProcedureDelegateOutcome { task: 7, step: 1, child: Some(100) });
    domain
}

fn read_incident(domain: &mut Domain) -> Result<ClientDocument, DocumentMissing> {
    let read = Token::new(501);
    event(
        domain,
        2,
        Event::DocumentPrepare { token: read, subject: ClientSubject::Incident { project: 1, incident: 12 } },
    );
    let mut result = event(domain, 2, Event::ReadDocument { scope: ClientScope::Project(1), read, party: 1 });
    let Request::ReadAnswered { answer, .. } = result.pop().expect("one owner answer") else {
        panic!("expected read answer")
    };
    answer
}

fn incident_verdict(child: u64) -> WatchMessage {
    WatchMessage::Triage {
        child,
        verdict: TriageVerdict::Incident { alerts: Box::new([12]), service: service(), severity: 3 },
    }
}

#[test]
fn only_the_retained_triage_child_can_open_an_incident_and_noise_opens_none() {
    let mut domain = incident_owner();
    let unrelated = event(
        &mut domain,
        2,
        Event::WatchStep { task: 7, step: 2, batch: 11, messages: Box::new([incident_verdict(999)]) },
    );
    assert!(has_request(&unrelated, ExpectedRequest::Wait));
    assert_eq!(read_incident(&mut domain), Err(DocumentMissing::Unknown));
    let malformed = event(
        &mut domain,
        2,
        Event::WatchStep {
            task: 7,
            step: 4,
            batch: 13,
            messages: Box::new([WatchMessage::InvalidTriage { child: 100 }]),
        },
    );
    assert!(has_request(&malformed, ExpectedRequest::Verdict));
    let noise = event(
        &mut domain,
        2,
        Event::WatchStep {
            task: 7,
            step: 3,
            batch: 12,
            messages: Box::new([WatchMessage::Triage { child: 100, verdict: TriageVerdict::Noise }]),
        },
    );
    assert!(has_request(&noise, ExpectedRequest::Wait));
    assert_eq!(read_incident(&mut domain), Err(DocumentMissing::Unknown));
    observe(&mut domain, 3, fact(3, 20));
    let read = Token::new(502);
    event(
        &mut domain,
        3,
        Event::DocumentPrepare { token: read, subject: ClientSubject::Alert { project: 1, alert: 12 } },
    );
    let mut answer = event(&mut domain, 3, Event::ReadDocument { scope: ClientScope::Project(1), read, party: 1 });
    let Some(Request::ReadAnswered {
        answer: Ok(ClientDocument::Alert { alert, raised, state, fact: observed }), ..
    }) = answer.pop()
    else {
        panic!("noise still has an alert account")
    };
    assert_eq!(alert.number, 12);
    assert_eq!(raised, Wall::from_nanos(1_000_000_000));
    assert_eq!(state, IncidentState::Resolved);
    assert_eq!(observed, Some(fact(3, 20)));
    assert_eq!(read_incident(&mut domain), Err(DocumentMissing::Unknown));
}

#[test]
fn the_lead_is_unknown_until_the_same_step_outcome_and_a_conflict_never_replaces_it() {
    let mut domain = incident_owner();
    let selected = event(
        &mut domain,
        2,
        Event::WatchStep { task: 7, step: 2, batch: 11, messages: Box::new([incident_verdict(100)]) },
    );
    assert!(has_request(&selected, ExpectedRequest::Lead));
    let ClientDocument::Incident { incident, .. } = read_incident(&mut domain).expect("owner opened incident") else {
        panic!()
    };
    assert_eq!(incident.lead, None);
    let wrong = event(&mut domain, 2, Event::ProcedureDelegateOutcome { task: 7, step: 99, child: Some(999) });
    assert!(has_request(&wrong, ExpectedRequest::UnknownStep));
    event(&mut domain, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: Some(200) });
    let conflict = event(&mut domain, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: Some(999) });
    assert!(has_request(&conflict, ExpectedRequest::Conflict));
    let ClientDocument::Incident { incident, .. } = read_incident(&mut domain).expect("owner retained incident") else {
        panic!()
    };
    assert_eq!(incident.lead, Some(200));
    assert_eq!(incident.alerts.as_ref(), &[12]);
    assert_eq!(incident.watch, 7);
    // A distinct retained step naming an already-owned incident cannot replace its lead.
    event(
        &mut domain,
        2,
        Event::Restore {
            record: Record::Delegation(Delegation {
                task: 7,
                step: 3,
                project: 1,
                kind: DelegationKind::Lead { incident: 12 },
                child: None,
                settled: false,
            }),
        },
    );
    let other_step = event(&mut domain, 2, Event::ProcedureDelegateOutcome { task: 7, step: 3, child: Some(999) });
    assert!(has_request(&other_step, ExpectedRequest::Conflict));
    let ClientDocument::Incident { incident, .. } = read_incident(&mut domain).unwrap() else { panic!() };
    assert_eq!(incident.lead, Some(200));
}

#[test]
fn the_lead_step_and_incident_survive_a_cold_start_and_the_watch_ending() {
    use alloc::collections::BTreeMap;
    let mut domain = incident_owner();
    let mut rows = BTreeMap::new();
    let watch = Record::Watch(domain.watches.get(&7).expect("live W").clone());
    rows.insert(watch.key(), watch);
    // Independent committed receipts reconstruct the owner before and after the outcome.
    for request in &event(
        &mut domain,
        2,
        Event::WatchStep { task: 7, step: 2, batch: 11, messages: Box::new([incident_verdict(100)]) },
    ) {
        if let Request::Save { record } = request {
            rows.insert(record.key(), record.clone());
        }
    }
    let mut restarted = Domain::new(&limits());
    for record in rows.values() {
        event(&mut restarted, 2, Event::Restore { record: record.clone() });
    }
    let ClientDocument::Incident { incident, .. } = read_incident(&mut restarted).unwrap() else { panic!() };
    assert_eq!(incident.lead, None, "no lead is invented at a journal cut before the outcome");
    for request in &event(&mut restarted, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: Some(200) }) {
        if let Request::Save { record } = request {
            rows.insert(record.key(), record.clone());
        }
    }
    for request in &event(&mut restarted, 2, Event::StopWatch { task: 7 }) {
        if let Request::Erase { key } = request {
            rows.remove(key);
        }
    }
    assert!(!rows.contains_key(&RecordKey::Watch(7)), "watch ending is durable");
    let mut again = Domain::new(&limits());
    for record in rows.values() {
        event(&mut again, 2, Event::Restore { record: record.clone() });
    }
    let ClientDocument::Incident { incident, .. } = read_incident(&mut again).unwrap() else { panic!() };
    assert_eq!(incident.lead, Some(200));
    let conflict = event(&mut again, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: Some(300) });
    assert!(has_request(&conflict, ExpectedRequest::Conflict));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExpectedRequest {
    Triage,
    Lead,
    Wait,
    UnknownStep,
    Conflict,
    Verdict,
}

fn has_request(requests: &Queue<Request>, expected: ExpectedRequest) -> bool {
    for request in requests {
        let found = match request {
            Request::WatchDecision { decision, .. } => match decision {
                WatchDecision::Triage { .. } => Some(ExpectedRequest::Triage),
                WatchDecision::Lead { .. } => Some(ExpectedRequest::Lead),
                WatchDecision::Wait => Some(ExpectedRequest::Wait),
                WatchDecision::Hold => None,
            },
            Request::AssociationRefused { reason, .. } => match reason {
                AssociationRefusal::UnknownStep => Some(ExpectedRequest::UnknownStep),
                AssociationRefusal::Conflict => Some(ExpectedRequest::Conflict),
                AssociationRefusal::Verdict => Some(ExpectedRequest::Verdict),
                AssociationRefusal::Full | AssociationRefusal::Template => None,
            },
            Request::Document { .. }
            | Request::ReadAnswered { .. }
            | Request::Marked { .. }
            | Request::WatchInterest { .. }
            | Request::Closed { .. }
            | Request::Released { .. }
            | Request::Restarted { .. }
            | Request::Verdict { .. }
            | Request::Answer { .. }
            | Request::StagedReadAnswer { .. }
            | Request::News { .. }
            | Request::Health { .. }
            | Request::Triage { .. }
            | Request::WakeProcedure { .. }
            | Request::Described { .. }
            | Request::Refused { .. }
            | Request::Make { .. }
            | Request::Outcome { .. }
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::System(..)
            | Request::Changed { .. } => None,
        };
        if found == Some(expected) {
            return true;
        }
    }
    false
}

#[test]
fn a_refused_lead_creation_keeps_its_step_and_never_accepts_a_later_child() {
    let mut domain = incident_owner();
    event(
        &mut domain,
        2,
        Event::WatchStep { task: 7, step: 2, batch: 11, messages: Box::new([incident_verdict(100)]) },
    );
    let receipt = event(&mut domain, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: None });
    let mut restarted = Domain::new(&limits());
    for request in &receipt {
        if let Request::Save { record } = request {
            event(&mut restarted, 2, Event::Restore { record: record.clone() });
        }
    }
    let retained = restarted.delegations.get(&(7, 2)).expect("refused creation retains its exact lead step");
    assert!(retained.settled);
    assert_eq!(retained.child, None);
    let later = event(&mut restarted, 2, Event::ProcedureDelegateOutcome { task: 7, step: 2, child: Some(200) });
    assert!(has_request(&later, ExpectedRequest::Conflict));
    let ClientDocument::Incident { incident, .. } = read_incident(&mut restarted).expect("retained incident") else {
        panic!()
    };
    assert_eq!(incident.lead, None);
}

#[test]
fn restored_effect_timers_wait_for_read_afresh() {
    let mut domain = Domain::new(&limits());
    let key = Key::procedure([1; 16], 7, 3);
    event(
        &mut domain,
        2,
        Event::Restore {
            record: Record::Outbox(Entry {
                project: Some(1),
                number: 3,
                key,
                effect: Effect { rule: Box::from(*b"checkout-errors"), until: 100 },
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
    let Some(Request::System(SystemRequest::FindSilence { .. })) = out.pop() else {
        panic!("system lookup resumes after read afresh");
    };
}

#[test]
fn valid_refuses_each_unrepresentable_limit() {
    let base = limits();
    assert!(valid(&base));
    for (condition, invalid) in [
        ("positive name bytes", Limits { name_bytes: 0, ..base }),
        ("positive answer bytes", Limits { answer_bytes: 0, ..base }),
        ("positive attempts", Limits { max_attempts: 0, ..base }),
        ("positive retry", Limits { retry_after_seconds: 0, ..base }),
        ("subscriber count", Limits { subscribers_per_alert: 9, ..base }),
        ("closing subscriptions and watches", Limits { subscriptions: u32::MAX, ..base }),
        ("closing effect count", Limits { effects: u32::MAX, ..base }),
        ("watched service product", Limits { services_per_watch: u32::MAX, ..base }),
        ("subscribed and watched service count", Limits { subscriptions: u32::MAX - 1, ..base }),
        ("incident product", Limits { alerts_per_batch: u32::MAX, ..base }),
        ("incident refresh count", Limits { alerts_per_batch: u32::MAX / 2 - 2, ..base }),
        (
            "step association count",
            Limits {
                vocabulary: Vocabulary::reference(),
                watches: 2,
                alerts_per_batch: u32::MAX / 2,
                services_per_watch: 0,
                subscriptions: 0,
                subscribers_per_alert: 0,
                effects: 0,
                ..base
            },
        ),
        (
            "message subscription count",
            Limits {
                vocabulary: Vocabulary::reference(),
                watches: 1,
                alerts_per_batch: u32::MAX - 2,
                services_per_watch: 0,
                subscriptions: 2,
                subscribers_per_alert: 0,
                effects: 0,
                ..base
            },
        ),
        (
            "message final slot",
            Limits {
                vocabulary: Vocabulary::reference(),
                watches: 1,
                alerts_per_batch: u32::MAX - 1,
                services_per_watch: 0,
                subscriptions: 0,
                subscribers_per_alert: 0,
                effects: 0,
                ..base
            },
        ),
    ] {
        assert!(!valid(&invalid), "{condition}");
    }
}

#[test]
fn validity_does_not_price_retained_heap() {
    let limits = Limits { services: u32::MAX, name_bytes: u32::MAX, samples_per_service: u32::MAX, ..limits() };
    assert!(valid(&limits));
}

// A stale prior fact keeps the judge waiting; the next count changes health.
const HEALTH_SUBSCRIBER: u64 = 7;
const WAITING_JUDGE: Token = Token::new(1);
const FRESH_SECONDS: u64 = 30;

fn subscribe_health(domain: &mut Domain) {
    event(
        domain,
        FRESH_SECONDS,
        Event::Subscribe { task: HEALTH_SUBSCRIBER, topic: Topic::Health(service()), wake_at: 5, keep_at: 1 },
    );
}

fn health_fixture() -> Domain {
    let mut domain = Domain::new(&limits());
    event(&mut domain, 0, Event::System(SystemEvent::Fact { service: service(), fact: fact(0, 20) }));
    health_changed(&mut domain);
    subscribe_health(&mut domain);
    event(
        &mut domain,
        FRESH_SECONDS,
        Event::Judge {
            token: WAITING_JUDGE,
            requirement: Requirement::HealthyReplicaElsewhere,
            service: service(),
            freshness: 0,
        },
    );
    domain
}

fn settle_health(domain: &mut Domain, healthy_replicas: u32) -> Queue<Request> {
    event(
        domain,
        FRESH_SECONDS,
        Event::System(SystemEvent::Fact {
            service: service(),
            fact: Fact { healthy_replicas, ..fact(FRESH_SECONDS, 20) },
        }),
    )
}

fn health_changed(domain: &mut Domain) -> Queue<Request> {
    event(domain, FRESH_SECONDS, Event::System(SystemEvent::HealthChanged { service: service() }))
}

#[test]
fn the_fact_answers_the_judge_and_only_the_news_tells_subscribers() {
    let mut domain = health_fixture();
    let mut settled = settle_health(&mut domain, 1);
    assert_eq!(settled.pop(), Some(Request::Changed { service: service() }));
    assert_eq!(settled.pop(), Some(Request::Verdict { token: WAITING_JUDGE, verdict: Verdict::Refuse }));
    assert!(settled.is_empty());

    // Both counts are healthy: a count change still carries news.
    let mut news = health_changed(&mut domain);
    assert_eq!(
        news.pop(),
        Some(Request::Health {
            service: service(),
            healthy: true,
            subscribers: Box::new([Classed {
                task: HEALTH_SUBSCRIBER,
                subscription: HEALTH_SUBSCRIBER,
                class: Class::Keep
            }]),
        })
    );
    assert!(news.is_empty());
}

#[test]
fn deferred_health_rechecks_the_kept_replica_count() {
    let mut domain = health_fixture();
    settle_health(&mut domain, 1);
    settle_health(&mut domain, 2);
    assert!(health_changed(&mut domain).is_empty(), "the count returned to the first baseline; no judge runs again");
}

#[test]
fn two_health_settlements_leave_only_one_unhealthy_news() {
    let mut domain = health_fixture();
    settle_health(&mut domain, 1);
    settle_health(&mut domain, 0);
    let mut news = health_changed(&mut domain);
    assert_eq!(
        news.pop(),
        Some(Request::Health {
            service: service(),
            healthy: false,
            subscribers: Box::new([Classed {
                task: HEALTH_SUBSCRIBER,
                subscription: HEALTH_SUBSCRIBER,
                class: Class::Wake
            }]),
        })
    );
    assert!(news.is_empty());
    assert!(health_changed(&mut domain).is_empty(), "news takes the pending count");
}

#[test]
fn neither_a_first_nor_an_invalid_fact_leaves_health_news() {
    let mut domain = Domain::new(&limits());
    subscribe_health(&mut domain);
    settle_health(&mut domain, 2);
    assert!(health_changed(&mut domain).is_empty(), "first observation has no prior count");
    let invalid = Fact {
        healthy_replicas: 0,
        load: Box::new([LoadPoint { at: 0, percent: 20 }; SAMPLES_PER_SERVICE + 1]),
        ..fact(FRESH_SECONDS, 20)
    };
    let rejected =
        event(&mut domain, FRESH_SECONDS, Event::System(SystemEvent::Fact { service: service(), fact: invalid }));
    assert!(rejected.is_empty());
    assert!(health_changed(&mut domain).is_empty(), "an invalid observation changes nothing");
}

fn triage_fields(alerts: &[u8]) -> Box<[ResultField]> {
    Box::new([
        ResultField { name: Box::from(&b"alerts"[..]), value: Box::from(alerts) },
        ResultField { name: Box::from(&b"environment"[..]), value: Box::from(&b"production"[..]) },
        ResultField { name: Box::from(&b"service"[..]), value: Box::from(&b"checkout"[..]) },
        ResultField { name: Box::from(&b"severity"[..]), value: Box::from(&b"3"[..]) },
    ])
}

#[test]
fn a_closed_verdict_translates_only_explicit_machine_fields_to_the_watch() {
    let bounds = limits();
    let limits = &bounds;
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 1, fields: Box::new([]) }, limits),
        WatchMessage::Triage { child: 100, verdict: TriageVerdict::Noise }
    );
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 2, fields: triage_fields(b"12 13") }, limits),
        WatchMessage::Triage {
            child: 100,
            verdict: TriageVerdict::Incident {
                alerts: Box::new([12, 13]),
                service: Service::new(Box::from(&b"production"[..]), Box::from(&b"checkout"[..])),
                severity: 3,
            }
        }
    );
}

#[test]
fn malformed_machine_fields_are_refused_without_reading_an_explanation() {
    let bounds = limits();
    let limits = &bounds;
    for alerts in [b"".as_slice(), b"12 ", b"12 report 13", b"18446744073709551616"] {
        assert_eq!(
            watch_result(100, &ResultKind::Verdict { code: 2, fields: triage_fields(alerts) }, limits),
            WatchMessage::InvalidTriage { child: 100 }
        );
    }
    let mut fields = triage_fields(b"12");
    fields[1].name = Box::from(&b"alerts"[..]);
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 2, fields }, limits),
        WatchMessage::InvalidTriage { child: 100 }
    );
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 2, fields: Box::new([]) }, limits),
        WatchMessage::InvalidTriage { child: 100 }
    );
}

#[test]
fn watch_contract_and_spec_use_the_deployments_identifiers() {
    let mut bounds = limits();
    bounds.vocabulary.noise_verdict = 7;
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 1, fields: Box::new([]) }, &bounds),
        WatchMessage::InvalidTriage { child: 100 }
    );
    assert_eq!(
        watch_result(100, &ResultKind::Verdict { code: 7, fields: Box::new([]) }, &bounds),
        WatchMessage::Triage { child: 100, verdict: TriageVerdict::Noise }
    );
    bounds.vocabulary.watch_template_parameter = 13;
    let mut spec = Spec {
        parameters: Box::new([
            Parameter::Bytes { name: 1, value: Box::from(*b"prod") },
            Parameter::Bytes { name: 2, value: Box::from(*b"checkout") },
            Parameter::Number { name: 3, value: 9 },
        ]),
    };
    assert_eq!(watch_spec(&spec, &bounds.vocabulary), None);
    spec.parameters[2] = Parameter::Number { name: 13, value: 9 };
    assert_eq!(watch_spec(&spec, &bounds.vocabulary), Some(WatchSpec { service: service(), template: 9 }));
}

#[test]
fn requirements_take_the_deployments_identifiers_and_thresholds() {
    let policy = Requirements {
        healthy_replica_requirement: 1,
        low_load_requirement: 9,
        scale_down_load_percent: 12,
        scale_down_load_seconds: 600,
        freshness_seconds: 60,
    };
    assert_eq!(translate::requirement(2, &policy), None);
    assert_eq!(translate::requirement(9, &policy), Some(Requirement::LoadBelow { percent: 12, for_seconds: 600 }));
}

fn port_event(domain: &mut Domain, input: Event) -> Queue<Out> {
    let env = Env { now: Time::from_nanos(0), wall: Wall::from_nanos(0), limits: limits() };
    let mut out = Queue::uncapped();
    step(domain, &env, input, &mut out);
    out
}

fn logs(max_bytes: u32) -> Read {
    Read::Logs { service: service(), window: Window { from: 0, through: 1 }, filter: Box::new([]), max_bytes }
}

#[test]
fn a_staged_reads_answer_stays_in_the_decision() {
    let mut domain = Domain::new(&limits());
    let token = Token::new(1);
    let read = logs(4);
    let mut sent = port_event(&mut domain, Event::StagedRead { token, read: read.clone() });
    let Some(Out::Now(Now::System(SystemRequest::Read { token: named, read: asked }))) = sent.pop() else {
        panic!("a bounded read goes through the journal's door");
    };
    assert_eq!((named, asked), (token, read));
    assert!(sent.is_empty());
    let mut answered =
        port_event(&mut domain, Event::System(SystemEvent::ReadDone { token, bytes: Box::from(*b"line two") }));
    let Some(Out::StagedReadAnswer { token: named, bytes: Some(bytes) }) = answered.pop() else {
        panic!("a staged read answers the engine in this decision");
    };
    assert_eq!((named, bytes.as_ref()), (token, &b"line"[..]));
    assert!(answered.is_empty());
}

#[test]
fn only_a_staged_reads_refusal_leaves_the_connector() {
    let mut domain = Domain::new(&limits());
    let token = Token::new(1);
    let invalid = logs(limits().answer_bytes.checked_add(1).expect("one byte over the read limit"));
    assert!(port_event(&mut domain, Event::Read { token, read: invalid.clone() }).is_empty());
    let mut refused = port_event(&mut domain, Event::StagedRead { token, read: invalid });
    let Some(Out::StagedReadAnswer { token: named, bytes: None }) = refused.pop() else {
        panic!("a staged read refusal answers the engine in this decision");
    };
    assert_eq!(named, token);
    assert!(refused.is_empty());
}

#[test]
fn the_port_describes_its_prepared_effect_and_makes_only_the_released_entry() {
    use jig_domain_contract::{self as jig, effects};
    let mut domain = Domain::new(&limits()).with_contract(
        jig::Connector(1),
        Requirements {
            healthy_replica_requirement: 1,
            low_load_requirement: 2,
            scale_down_load_percent: 20,
            scale_down_load_seconds: 1800,
            freshness_seconds: 60,
        },
    );
    let owner = Token::new(42);
    let effect = Effect { rule: Box::from(*b"checkout-errors"), until: 120 };
    assert!(port_event(&mut domain, Event::StageEffect { owner, effect: effect.clone() }).is_empty());
    let mut described = port_event(&mut domain, Event::Ask(jig::Ask::Effects(effects::Ask::Describe { owner })));
    let Some(Out::Up(jig::Up::Effects(effects::Up::Described { owner: answered, description }))) = described.pop()
    else {
        panic!("expected the connector's synchronous description");
    };
    assert_eq!((answered, description.connector, description.purpose), (owner, 1, 120));
    assert_eq!(description.effect.name.segments, Resource::AlertRule(effect.rule.clone()).segments());
    assert!(described.is_empty());
    let key = effects::EffectKey {
        deployment: [1; 16],
        task: 7,
        origin: effects::EffectPurpose::Procedure { purpose: 120 },
        purpose: 120,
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
    let Some(Out::Held(Held::System(SystemRequest::Silence { key, effect: sent, .. }))) = made.pop() else {
        panic!("Make sends the typed effect")
    };
    assert_eq!(key.task, 7);
    assert_eq!(sent, effect);
    assert!(made.is_empty());
}

#[test]
fn the_port_acknowledges_a_project_release() {
    use jig_domain_contract::{self as jig, lifecycle};
    let mut domain = Domain::new(&limits());
    let mut out =
        port_event(&mut domain, Event::Ask(jig::Ask::Lifecycle(lifecycle::Ask::ReleaseProject { project: 17 })));
    let Some(Out::Up(jig::Up::Lifecycle(lifecycle::Up::Released { project }))) = out.pop() else {
        panic!("expected the connector's release acknowledgement");
    };
    assert_eq!(project, 17);
    assert!(out.is_empty());
}
