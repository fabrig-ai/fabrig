//! Admitted continuations and separate news at the root's watermark (domain/root.md, 3).
use jig_domain_contract::{self as contract, Up, topics};
use jig_domain_core as core;
use jig_domain_core::engine::Peer;
use jig_domain_core::engine::host::Assemble;
use jig_domain_host as host;
use jig_domain_tasks as tasks;
use jig_ops_domain as root;
use jig_ops_domain_connectors::{Connector, number};
use jig_ops_domain_infrastructure as infra;
use jig_ops_domain_observability as obs;
use jig_ops_world::direct::Driver;
use skein_lib::{Duration, ReplyTo, Token};
use std::collections::BTreeSet;

const SEED: u64 = 9205;
const ADMITTED_TASK: u64 = 7;
const FIRST: Token = Token::new(960);
const SECOND: Token = Token::new(961);
const THIRD: Token = Token::new(962);
const READ_BYTES: u32 = 128;
const ONCE: usize = 1;
const ONE_REFUSAL: u64 = 1;
// One activation u64, one completion u32 and one position u32.
const CALL_NAME_BYTES: usize = 16;
// A held head, the next new event and its following completion.
const HELD_INPUTS: usize = 3;
const CHAT: u64 = 1;

fn new_work() -> root::Event {
    root::Event::Observability(obs::Event::Subscribe {
        task: ADMITTED_TASK,
        topic: obs::Topic::Alerts(jig_ops_world::service()),
        wake_at: 5,
        keep_at: 1,
    })
}

fn read(token: Token) -> root::Event {
    root::Event::Observability(obs::Event::Read {
        token,
        read: obs::Read::Logs {
            service: jig_ops_world::service(),
            window: obs::Window { from: 0, through: 1 },
            filter: Box::new([]),
            max_bytes: READ_BYTES,
        },
    })
}

fn read_done(token: Token, bytes: &[u8]) -> root::Event {
    root::Event::Observability(obs::Event::System(obs::SystemEvent::ReadDone { token, bytes: bytes.into() }))
}

fn replies(driver: &Driver) -> Vec<(Token, &[u8])> {
    driver
        .released
        .iter()
        .filter_map(|output| {
            if let root::Output::Observability(root::ObservabilityOutput::Now(obs::Now::ReadAnswer {
                token: owner,
                bytes,
            })) = output
            {
                Some((*owner, bytes.as_ref()))
            } else {
                None
            }
        })
        .collect()
}

fn health_fact(replicas: u32) -> root::Event {
    root::Event::Observability(obs::Event::System(obs::SystemEvent::Fact {
        service: jig_ops_world::service(),
        fact: obs::Fact {
            observed: 0,
            healthy_replicas: replicas,
            errors: 0,
            error_rate_percent: 0,
            load_percent: 10,
            load: Box::new([]),
        },
    }))
}

fn service_fact(revision: u64) -> root::Event {
    root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::Service {
        service: jig_ops_world::infra_service(),
        fact: infra::ServiceFact {
            version: b"v1".as_slice().into(),
            replicas: 2,
            healthy: true,
            revision,
            observed: 0,
        },
        other_hand: true,
    }))
}

fn absence() -> root::Event {
    root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::Environment {
        environment: jig_ops_world::infra_environment(),
        fact: None,
        other_hand: true,
    }))
}

fn health_news() -> root::Event {
    root::Event::Observability(obs::Event::System(obs::SystemEvent::HealthChanged {
        service: jig_ops_world::service(),
    }))
}

fn service_news() -> root::Event {
    root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::ServiceDrift {
        service: jig_ops_world::infra_service(),
    }))
}

fn environment_news() -> root::Event {
    root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::EnvironmentDrift {
        environment: jig_ops_world::infra_environment(),
    }))
}

fn drifts(driver: &Driver) -> usize {
    driver
        .transactions
        .iter()
        .flat_map(|(_, writes)| writes)
        .filter(|write| matches!(write, root::Write::Save(root::Record::Infrastructure(infra::Record::Drift(_)))))
        .count()
}

fn scale_driver() -> Driver {
    let mut driver = Driver::started(SEED);
    driver.send(service_fact(1));
    driver.send(service_news());
    driver.send(root::Event::Infrastructure(infra::Event::Names {
        task: ADMITTED_TASK,
        project: 1,
        resources: Box::new([infra::Resource::Service(jig_ops_world::infra_service())]),
    }));
    driver.send(root::Event::Infrastructure(infra::Event::Restore {
        record: infra::Record::Procedure(infra::ProcedureState {
            task: ADMITTED_TASK,
            chat: None,
            phase: infra::ProcedurePhase::ReadingFacts,
            procedure: infra::Procedure::Scale { service: jig_ops_world::infra_service(), replicas: 3, deadline: 100 },
        }),
    }));
    driver.settle();
    driver.transactions.clear();
    driver
}

fn ready_readers(driver: &Driver) -> usize {
    driver
        .transactions
        .iter()
        .flat_map(|(_, writes)| writes)
        .filter(|write| {
            matches!(write,
        root::Write::Save(root::Record::Infrastructure(infra::Record::Procedure(state)))
            if state.phase == infra::ProcedurePhase::FactsReady)
        })
        .count()
}

fn health_messages(driver: &Driver) -> BTreeSet<u64> {
    let mut messages = BTreeSet::new();
    for (_, writes) in &driver.transactions {
        for write in writes {
            if let root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) = write {
                for word in &row.inbox {
                    if matches!(word.kind, tasks::MessageKind::News { subscription: 1, .. }) {
                        messages.insert(word.number);
                    }
                }
            }
        }
    }
    messages
}

fn pressured_chat() -> Driver {
    let mut driver = Driver::started(SEED);
    driver.chat();
    driver.fill_to_watermark();
    driver
}

fn terminal_count(driver: &Driver) -> usize {
    driver
        .transactions
        .iter()
        .flat_map(|(_, writes)| writes)
        .filter(|write| {
            matches!(write, root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(_)))))
        })
        .count()
}

fn worker_call(owner: Token, writes: bool) -> host::FromAgent {
    let mut name = [0; CALL_NAME_BYTES];
    name[..8].copy_from_slice(&1_u64.to_be_bytes());
    name[8..12].copy_from_slice(&1_u32.to_be_bytes());
    host::FromAgent::Called {
        owner,
        call: Box::new(name),
        ask: host::Ask::Relay {
            tool: if writes { b"message".as_slice().into() } else { b"recall".as_slice().into() },
            writes,
            input: if writes {
                br#"{"target":99,"form":"words","words":"check the incident"}"#.as_slice().into()
            } else {
                Box::new([])
            },
            deadline: Duration::from_secs(30),
        },
    }
}

#[test]
fn admitted_work_is_taken_at_the_watermark() {
    let mut driver = pressured_chat();
    let returned = driver.returned;
    driver.send_piece(
        driver.owner,
        host::Piece { turn: 1, retry: 0, offset: 0, kind: host::LiveKind::Text, bytes: b"partial".as_slice().into() },
    );
    driver.send_agent(host::FromAgent::Finished {
        stopped: jig_domain_link::RunStop::empty(),
        owner: driver.owner,
        turns: 0,
        spent: 0,
        read: None,
        finish: host::Finish::Parked,
    });
    driver.send_agent(host::FromAgent::Gone { owner: driver.owner, detail: Box::new([]) });
    driver.fire(root::Timer::Infrastructure);
    driver.fire(root::Timer::Core(core::Timer::Fleet));
    assert_eq!(driver.returned, returned, "records and retries of admitted work enter at the watermark");
    driver.settle();
    assert_eq!(terminal_count(&driver), ONCE);
}

#[test]
fn a_health_fact_settles_under_load_and_its_news_waits() {
    let mut driver = Driver::started(SEED);
    driver.chat();
    let connector = number(Connector::Observability);
    driver.send(root::Event::Jig(core::Event::Connector(
        contract::Connector(connector),
        Up::Topics(topics::Up::Subscribe {
            reply: ReplyTo::new(FIRST),
            task: CHAT,
            subscription: tasks::Subscription {
                number: 1,
                kind: tasks::SubscriptionKind::Topic { connector, topic: 1 },
            },
        }),
    )));
    driver.send(root::Event::Observability(obs::Event::Subscribe {
        task: CHAT,
        topic: obs::Topic::Health(jig_ops_world::service()),
        wake_at: 5,
        keep_at: 1,
    }));
    driver.send(health_fact(2));
    driver.send(health_news());
    driver.settle();
    driver.fill_to_watermark();
    root::try_step(&mut driver.domain, &driver.env, health_fact(1)).expect("settlement is taken at the watermark");
    let rest = root::try_step(&mut driver.domain, &driver.env, health_news()).expect_err("news waits");
    assert!(
        matches!(&rest, root::Event::Observability(obs::Event::System(obs::SystemEvent::HealthChanged { service })) if *service == jig_ops_world::service())
    );
    driver.collect();
    assert!(health_messages(&driver).is_empty(), "settlement sends no health news");
    driver.settle();
    assert!(health_messages(&driver).is_empty());
    driver.send(rest);
    driver.settle();
    assert_eq!(health_messages(&driver).len(), ONCE, "one durable health message");
}

#[test]
fn a_service_fact_settles_under_load_and_its_drift_waits() {
    let mut driver = scale_driver();
    driver.fill_to_watermark();
    root::try_step(&mut driver.domain, &driver.env, service_fact(2)).expect("settlement is taken at the watermark");
    let rest = root::try_step(&mut driver.domain, &driver.env, service_news()).expect_err("news waits");
    assert!(
        matches!(&rest, root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::ServiceDrift { service })) if *service == jig_ops_world::infra_service())
    );
    driver.collect();
    assert_eq!(drifts(&driver), 0, "drift has not run");
    assert_eq!(ready_readers(&driver), ONCE, "the scale reader advances in the admitted part");
    driver.settle();
    driver.send(rest);
    driver.settle();
    assert_eq!(drifts(&driver), ONCE);
    assert_eq!(ready_readers(&driver), ONCE, "drift does not replay settlement");
}

#[test]
fn an_environment_absence_settles_under_load_and_its_drift_waits() {
    let mut driver = Driver::started(SEED);
    driver.send(root::Event::Infrastructure(infra::Event::Restore {
        record: infra::Record::Made {
            environment: jig_ops_world::infra_environment(),
            key: infra::Key::procedure([1; 16], ADMITTED_TASK, 3),
            project: Some(1),
        },
    }));
    driver.send(root::Event::Infrastructure(infra::Event::Names {
        task: ADMITTED_TASK,
        project: 1,
        resources: Box::new([infra::Resource::Environment(jig_ops_world::infra_environment())]),
    }));
    driver.send(root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::Environment {
        environment: jig_ops_world::infra_environment(),
        other_hand: false,
        fact: Some(infra::EnvironmentFact {
            created_by: infra::Key::procedure([1; 16], ADMITTED_TASK, 3),
            ready_at: 0,
            until: 100,
            price: 20,
        }),
    })));
    driver.settle();
    driver.fill_to_watermark();
    root::try_step(&mut driver.domain, &driver.env, absence()).expect("settlement is taken at the watermark");
    let rest = root::try_step(&mut driver.domain, &driver.env, environment_news()).expect_err("news waits");
    assert!(
        matches!(&rest, root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::EnvironmentDrift { environment })) if *environment == jig_ops_world::infra_environment())
    );
    driver.settle();
    driver.send(rest);
    driver.settle();
    assert_eq!(drifts(&driver), ONCE);
}

#[test]
fn completions_pass_a_held_new_event_in_order() {
    let mut driver = Driver::started(SEED);
    for token in [FIRST, SECOND, THIRD] {
        driver.send(read(token));
    }
    driver.fill_to_watermark();
    for event in
        [new_work(), read_done(SECOND, b"second"), read_done(FIRST, b"first"), new_work(), read_done(THIRD, b"third")]
    {
        driver.enqueue(event);
    }
    driver.drive_inputs_once();
    assert_eq!(replies(&driver), [(SECOND, b"second".as_slice()), (FIRST, b"first".as_slice())]);
    driver.settle();
    assert_eq!(
        replies(&driver),
        [(SECOND, b"second".as_slice()), (FIRST, b"first".as_slice()), (THIRD, b"third".as_slice())]
    );
}

#[test]
fn the_settlement_passes_the_held_head_but_its_news_ends_the_pass() {
    let mut driver = scale_driver();
    driver.send(read(SECOND));
    driver.fill_to_watermark();
    for event in [new_work(), service_fact(2), service_news(), read_done(SECOND, b"second")] {
        driver.enqueue(event);
    }
    driver.drive_inputs_once();
    assert_eq!(driver.events.len(), HELD_INPUTS, "the held head, drift and completion retain their places");
    assert!(matches!(driver.events.front(), Some(root::Event::Observability(obs::Event::Subscribe { .. }))));
    assert!(matches!(
        driver.events.get(1),
        Some(root::Event::Infrastructure(infra::Event::System(infra::SystemEvent::ServiceDrift { .. })))
    ));
    assert!(replies(&driver).is_empty(), "the pass ends at the next new event");
    assert_eq!(ready_readers(&driver), ONCE);
    assert_eq!(drifts(&driver), 0);
    driver.settle();
    assert_eq!(ready_readers(&driver), ONCE, "settlement is never replayed");
    assert_eq!(drifts(&driver), ONCE);
    assert_eq!(replies(&driver), [(SECOND, b"second".as_slice())]);
}

#[test]
fn a_service_returning_to_its_baseline_cancels_deferred_drift() {
    let mut driver = scale_driver();
    driver.fill_to_watermark();
    driver.send(service_fact(2));
    driver.send_retaining(service_news());
    driver.send(service_fact(1));
    driver.enqueue(service_news());
    driver.settle();
    assert_eq!(drifts(&driver), 0, "news compares the first baseline with the latest fact");
    assert_eq!(ready_readers(&driver), ONCE);
}

#[test]
fn a_decoded_answer_finishes_its_admitted_run_under_pressure() {
    let mut driver = pressured_chat();
    let returned = driver.returned;
    driver.send_agent(host::FromAgent::Finished {
        stopped: jig_domain_link::RunStop::empty(),
        owner: driver.owner,
        turns: 0,
        spent: 0,
        read: None,
        finish: host::Finish::Ended { outcome: b"result".as_slice().into() },
    });
    driver.send_agent(host::FromAgent::Gone { owner: driver.owner, detail: Box::new([]) });
    assert_eq!(driver.returned, returned);
    assert!(driver.notices.is_empty(), "the terminal acknowledgement waits for its commit");
    driver.settle();
    assert_eq!(terminal_count(&driver), ONCE);
    assert_eq!(driver.notices.len(), ONCE, "one committed terminal acknowledgement");
}

#[test]
fn a_call_answer_and_its_released_callback_enter_under_pressure() {
    let mut driver = Driver::started(SEED);
    driver.chat();
    let call = driver.worker_call(worker_call(driver.owner, true));
    driver.send(call);
    driver.settle();
    let index = driver
        .released
        .iter()
        .position(|output| matches!(output, root::Output::Jig(Peer::Hosting(Assemble::Answer { .. }))))
        .expect("the admitted decoded call is decided");
    let root::Output::Jig(Peer::Hosting(Assemble::Answer { to, .. })) = driver.released.remove(index) else {
        unreachable!()
    };
    driver.fill_to_watermark();
    let returned = driver.returned;
    driver.send(root::Event::Jig(core::Event::Hosting(core::engine::host::Hosting::Answered {
        to,
        answer: Some(core::SettledCall {
            serial: 0,
            tool: b"message".as_slice().into(),
            answer: core::SettledAnswer::Host { error: true, body: b"invalid call".as_slice().into() },
        }),
    })));
    assert_eq!(driver.returned, returned);
    assert!(
        !driver.agent_requests.iter().any(|output| matches!(output, host::ToAgent::Answer { .. })),
        "the answer waits for its commit"
    );
    let commits = driver.pending.len();
    for _ in 0..commits {
        driver.commit_one();
        driver.fill_to_watermark();
    }
    assert!(!driver.callbacks_empty(), "the committed answer released its callback");
    let returned = driver.returned;
    driver.drive_inputs_once();
    assert_eq!(driver.returned, returned, "the released callback enters at the watermark");
    driver.settle();
    assert_eq!(
        driver.agent_requests.iter().filter(|output| matches!(output, host::ToAgent::Answer { .. })).count(),
        ONCE
    );
}

#[test]
fn an_applied_effect_settles_once_at_the_watermark() {
    const ENTRY: u64 = 3;
    const COPIES: usize = 2; // The same terminal twice.
    let key = obs::Key::procedure([1; 16], ADMITTED_TASK, ENTRY);
    let mut driver = Driver::started(SEED);
    driver.send(root::Event::Observability(obs::Event::Restore {
        record: obs::Record::Outbox(obs::Entry {
            project: Some(1),
            number: ENTRY,
            key,
            effect: obs::Effect { rule: b"rule".as_slice().into(), until: 100 },
            attempt: 1,
            deadline: 100,
            phase: obs::Phase::Sent,
        }),
    }));
    driver.settle();
    driver.fill_to_watermark();
    let returned = driver.returned;
    for _ in 0..COPIES {
        driver.send(root::Event::Observability(obs::Event::System(obs::SystemEvent::Applied {
            key,
            attempt: 1,
            outcome: obs::Outcome::Made,
        })));
    }
    assert_eq!(driver.returned, returned);
    driver.settle();
    assert_eq!(
        driver
            .transactions
            .iter()
            .flat_map(|(_, writes)| writes)
            .filter(|write| matches!(write,
        root::Write::Erase(root::Key::Observability(obs::RecordKey::Outbox(erased))) if *erased == key))
            .count(),
        ONCE
    );
}

#[test]
fn read_only_worker_calls_still_wait_as_new_work() {
    let mut driver = pressured_chat();
    let returned = driver.returned;
    let call = driver.worker_call(worker_call(driver.owner, false));
    driver.send_retaining(call);
    assert_eq!(driver.returned, returned + ONE_REFUSAL);
    assert!(matches!(
        driver.events.front(),
        Some(root::Event::Jig(core::Event::Host(_, core::engine::host::In::Call(call)))) if !call.writes
    ));
    driver.settle();
    assert_eq!(
        driver.agent_requests.iter().filter(|output| matches!(output, host::ToAgent::Answer { .. })).count(),
        ONCE
    );
}

#[test]
fn every_worker_call_entrance_classes_read_only_calls_as_new() {
    let mut driver = Driver::started(SEED);
    driver.chat();
    for input in [
        driver.worker_call(worker_call(driver.owner, false)),
        root::Event::Jig(core::Event::Host(
            core::engine::host::Channel(FIRST),
            core::engine::host::In::Call(Box::new(core::engine::host::Call {
                run: FIRST,
                attempt: FIRST,
                name: Box::new([]),
                tool: b"logs".as_slice().into(),
                input: Box::new([]),
                writes: false,
                deadline: Duration::from_secs(30),
                decoded: core::engine::host::Decoded::Answered(core::SettledAnswer::Host {
                    error: true,
                    body: Box::new([]),
                }),
            })),
        )),
    ] {
        assert_eq!(root::class(&input), root::Class::New);
    }
}

#[test]
fn news_without_a_baseline_waits_under_pressure_and_then_does_nothing() {
    let mut driver = Driver::started(SEED);
    driver.fill_to_watermark();
    for (settlement, news) in
        [(health_fact(2), health_news()), (service_fact(1), service_news()), (absence(), environment_news())]
    {
        assert_eq!(root::class(&settlement), root::Class::Taken);
        root::try_step(&mut driver.domain, &driver.env, settlement).expect("settlement is taken at the watermark");
        assert_eq!(root::class(&news), root::Class::New);
        let returned = driver.returned;
        driver.send_retaining(news);
        assert_eq!(driver.returned, returned + ONE_REFUSAL, "even a hint with nothing to judge waits");
    }
    let writes = driver.transactions.len();
    driver.settle();
    assert_eq!(driver.transactions.len(), writes, "admitted news without a baseline makes no writes");
}
