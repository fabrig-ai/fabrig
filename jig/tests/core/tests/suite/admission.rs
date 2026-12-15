//! Admitted records and split facts at the watermark (programming-model.md, 7.1–7.2).

use super::admission_support;
use jig_core_world::fixtures::run;
use jig_core_world::world::World;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_host as host;
use jig_domain_people::ApplicationScope;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::{Duration, Token};

const WORKER: Token = Token::new(7);
const WATCHER: Token = Token::new(980);
const TURN: u32 = 1;
const SPENT: u64 = 3;
const BODY: &[u8] = b"kept turn";
const RESULT: &[u8] = b"finished work";
const OLD_STATE: u64 = 10;
const CHANGED_STATE: u64 = 11;
// One turn, one terminal, one party result, and one lost writer per story.
const ONCE: usize = 1;

#[test]
fn admitted_work_is_taken_at_the_watermark() {
    let mut driver = admission_support::report(9401);
    let (task, attempt) = run(&driver);
    driver.fill_to_watermark();
    let returned = driver.returned;
    for event in [
        jig_core_world::peers::piece(
            Token::new(7),
            task,
            attempt,
            jig_domain_link::Piece {
                retry: 0,
                kind: jig_domain_link::LiveKind::Text,
                turn: TURN,
                offset: 0,
                bytes: BODY.into(),
            },
        ),
        turn(task, attempt),
        answer(task, attempt),
        root::Event::Link {
            channel: WORKER,
            link: root::link::Event::Up(host::LinkUp::Logins { logins: Box::new([]) }),
        },
    ] {
        driver.offer(event);
    }
    assert_eq!(driver.returned, returned, "admitted worker records enter at the watermark");
    driver.drain();
    let writes: Vec<_> = driver.commits.iter().flatten().collect();
    assert_eq!(
        writes
            .iter()
            .filter(|write| matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Turn(row))))
        if row.task == task && row.attempt == attempt && row.turn == TURN))
            .count(),
        ONCE
    );
    assert_eq!(
        writes
            .iter()
            .filter(|write| matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Core(core::CoreRecord::Terminal(row))))
        if row.task == task && row.attempt == attempt))
            .count(),
        ONCE
    );
    assert_eq!(
        driver
            .released
            .iter()
            .filter(|request| matches!(request,
        root::Request::Deliver(root::Delivery::Party(core::engine::party::Out::Result { task: named, words, .. }))
        if *named == task && words.as_ref() == RESULT))
            .count(),
        ONCE
    );
    assert_eq!(worker_notices(&driver), [Some(TURN), None], "turn kept precedes terminal acknowledgement");
}

#[test]
fn a_need_arrival_waits_for_its_question_to_be_durable() {
    let (configuration, limits) = jig_core_world::faults::plan_fixture(9405);
    let mut driver = World::new(jig_core_world::world::Setup {
        seed: 9405,
        configuration: Some(configuration),
        limits,
        ..jig_core_world::world::Setup::default()
    });
    let parent = run(&driver);
    let task = parent.0;
    let mut member = jig_core_world::fixtures::member(&driver, tasks::Executor::Agent { charter: 1 }, b"ask parent");
    member.authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    let source = jig_core_world::fixtures::delegate(&mut driver, parent, 1, member);
    let (running, attempt) = run(&driver);
    assert_eq!(running, source);
    let (now, wall) = driver.clocks();
    driver.set_clock(now, wall);
    driver.manual = true;
    driver.commits.clear();
    driver.released.clear();
    driver.offer(root::Event::Engine(jig_core_kit::fixtures::run_act(
        core::CallKey { task: source, attempt, completion: 1, position: 0 },
        skein_lib::ReplyTo::new(Token::new(990)),
        1,
        ops::Op::Message { task, kind: tasks::MessageKind::Question, words: b"proceed?".as_slice().into() },
        None,
    )));
    driver.collect();
    assert!(driver.released.is_empty(), "the question's outputs wait for durability");
    assert!(
        driver.commits.iter().flatten().any(|write| matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
        if row.number == task && !row.question_lines.is_empty())),
        "the question was decided"
    );
    driver.commit_one();
    driver.collect();
    assert_eq!(
        driver
            .released
            .iter()
            .filter(|request| matches!(request,
        root::Request::Deliver(root::Delivery::Party(core::engine::party::Out::NeedArrived {
            party: 1, project: 1, task: named, needs: 1, ..
        })) if *named == task))
            .count(),
        ONCE
    );
    driver.drain();
    assert_eq!(
        driver
            .released
            .iter()
            .filter(|request| matches!(
                request,
                root::Request::Deliver(root::Delivery::Party(core::engine::party::Out::NeedArrived { .. }))
            ))
            .count(),
        ONCE
    );
}

#[test]
fn a_workers_call_waits_at_the_watermark() {
    let mut driver = admission_support::chat(9402);
    let (task, attempt) = run(&driver);
    driver.fill_to_watermark();
    let env = driver.env();
    let event = root::try_step(&mut driver.domain, &env, call(task, attempt)).expect_err("a call is new work");
    let root::Event::Link { channel, link: root::link::Event::Call(call) } = &event else {
        panic!("the worker's call returns unchanged")
    };
    assert_eq!((*channel, call.run.raw(), call.attempt.raw()), (WORKER, task, attempt));
    assert_eq!(
        (call.name.as_ref(), call.tool.as_ref(), call.writes, call.deadline),
        (b"held call".as_slice(), b"read".as_slice(), false, Duration::from_secs(1))
    );
    assert!(
        matches!(&call.decoded, core::engine::host::Decoded::Answered(core::SettledAnswer::Host { error: true, body }) if body.as_ref() == b"malformed")
    );
    driver.drain();
    let env = driver.env();
    root::try_step(&mut driver.domain, &env, event).expect("the same call enters after settlement");
}

#[test]
fn a_fact_settles_under_load_and_its_drift_waits() {
    let mut driver = watched_owner(9403);
    driver.fill_to_watermark();
    let event = root::Event::Connector { number: 1, event: connector::Event::System(changed_fact(&driver)) };
    let env = driver.env();
    root::try_step(&mut driver.domain, &env, event).expect("the fact settles at the watermark");
    let rest = refuse_drift(&mut driver);
    check_settlement_and_drift(&mut driver, rest);
}

#[test]
fn a_lost_writers_read_completes_under_load_and_its_drift_waits() {
    let (mut driver, writer) = admission_support::lost_resource_writer(9404);
    let (task, _) = run(&driver);
    let resource = resource_name();
    driver.fill_to_watermark();
    let event = root::Event::WriterRead { connector: 1, resource, event: changed_fact(&driver) };
    let env = driver.env();
    root::try_step(&mut driver.domain, &env, event).expect("the writer's fact settles at the watermark");
    let rest = refuse_drift(&mut driver);
    driver.collect();
    assert_eq!(
        driver
            .commits
            .iter()
            .flatten()
            .filter(|write| matches!(write,
        root::Write::Erase(root::Key::Core(core::Key::Tasks(tasks::Key::Writer(number)))) if *number == writer))
            .count(),
        ONCE,
        "the fresh read frees the lost writer under load"
    );
    driver.drain();
    assert_eq!(drift_writes(&driver, task), 0, "the read settles before its new drift");
    driver.offer(rest);
    driver.drain();
    assert_eq!(drift_writes(&driver, task), ONCE, "the resource owner drifts in one decision after admission");
}

fn refuse_drift(driver: &mut World) -> root::Event {
    let path = jig_test_connector_kit::path(1, 1);
    let drift = root::Event::Connector {
        number: 1,
        event: connector::Event::System(connector::SystemEvent::Drift { resource: path.clone() }),
    };
    let env = driver.env();
    let returned = root::try_step(&mut driver.domain, &env, drift).expect_err("drift waits at the watermark");
    assert!(
        matches!(
            &returned,
            root::Event::Connector {
                number: 1,
                event: connector::Event::System(connector::SystemEvent::Drift { resource }),
            } if *resource == path
        ),
        "drift returns unchanged"
    );
    returned
}

fn drift_writes(driver: &World, task: u64) -> usize {
    driver
        .commits
        .iter()
        .filter(|transaction| {
            transaction.iter().any(|write| {
                matches!(write,
        root::Write::Save(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))))
        if row.number == task && matches!(row.phase, tasks::Phase::Held { why: tasks::Hold::Drift, .. }))
            })
        })
        .count()
}

fn watched_owner(seed: u64) -> World {
    let mut driver = admission_support::resource_owner(seed);
    let task = driver.assignment().task;
    driver.offer(root::Event::WatchApplication {
        watcher: WATCHER,
        sign_in: driver.session(),
        scope: ApplicationScope::Project(1),
        number: 1,
        subject: connector::ClientSubject::Hold { project: 1, task },
        window: core::documents::Window { rows: driver.env().limits.engine.documents.rows, after: None },
    });
    driver.drain();
    driver.offer(root::Event::Engine(core::Event::Party(core::engine::party::In::Delivered { watcher: WATCHER })));
    driver.drain();
    driver
}

fn check_settlement_and_drift(driver: &mut World, rest: root::Event) {
    let (task, _) = run(driver);
    driver.collect();
    assert_eq!(facts(driver), [OLD_STATE], "refreshed document waits for preceding durability");
    driver.drain();
    assert_eq!(facts(driver), [OLD_STATE, CHANGED_STATE], "the admitted fact refreshes its watched subject");
    assert!(super::visible_escalation(&driver.domain, 1, task).is_none(), "drift waits with the new work");
    driver.offer(rest);
    driver.drain();
    assert_eq!(
        super::visible_escalation(&driver.domain, 1, task).expect("the changed resource holds its owner").why,
        tasks::Hold::Drift
    );
    assert_eq!(
        driver
            .released
            .iter()
            .filter(|request| matches!(request,
        root::Request::Deliver(root::Delivery::Link { channel: WORKER, down: host::LinkDown::Cancel { run, .. } })
        if run.raw() == task))
            .count(),
        ONCE,
        "drift fences its live owner once"
    );
}

fn facts(driver: &World) -> Vec<u64> {
    driver
        .released
        .iter()
        .filter_map(|request| {
            if let root::Request::Deliver(root::Delivery::ApplicationDocument { watcher: WATCHER, document, .. }) =
                request
                && let connector::ClientDocument::Hold { resources, .. } = document.as_ref()
            {
                return resources.iter().find_map(|resource| resource.fact.and_then(|fact| fact.state));
            }
            None
        })
        .collect()
}

fn resource_name() -> tasks::Name {
    tasks::Name { connector: 1, path: jig_test_connector_kit::path(1, 1).segments().into() }
}

fn changed_fact(driver: &World) -> connector::SystemEvent {
    connector::SystemEvent::Fact {
        resource: jig_test_connector_kit::path(1, 1),
        fact: connector::Fact { state: Some(CHANGED_STATE), observed: driver.env().wall, pending: false },
        origin: connector::Origin::Other,
    }
}

fn turn(task: u64, attempt: u64) -> root::Event {
    root::Event::Turn {
        channel: WORKER,
        task,
        attempt,
        turn: TURN,
        cumulative: SPENT,
        read: None,
        opens_window: true,
        refused: Box::new([]),
        transcript: BODY.into(),
    }
}

fn answer(task: u64, attempt: u64) -> root::Event {
    root::Event::Answer {
        channel: WORKER,
        task,
        attempt,
        cumulative: SPENT,
        read: None,
        refused: Box::new([]),
        end: tasks::End::Finished {
            result: tasks::TaskResult::Report { raised: Box::new([]), words: RESULT.into() },
            cancel_delegates: false,
        },
    }
}

fn call(task: u64, attempt: u64) -> root::Event {
    root::Event::Link {
        channel: WORKER,
        link: root::link::Event::Call(Box::new(core::engine::host::Call {
            run: Token::new(task),
            attempt: Token::new(attempt),
            name: b"held call".as_slice().into(),
            tool: b"read".as_slice().into(),
            input: Box::new([]),
            writes: false,
            deadline: Duration::from_secs(1),
            decoded: core::engine::host::Decoded::Answered(core::SettledAnswer::Host {
                error: true,
                body: b"malformed".as_slice().into(),
            }),
        })),
    }
}

fn worker_notices(driver: &World) -> Vec<Option<u32>> {
    driver
        .released
        .iter()
        .filter_map(|request| match request {
            root::Request::Deliver(root::Delivery::Link {
                channel: WORKER,
                down: host::LinkDown::TurnKept { turn, .. },
            }) => Some(Some(*turn)),
            root::Request::Deliver(root::Delivery::Link {
                channel: WORKER,
                down: host::LinkDown::Acknowledge { .. },
            }) => Some(None),
            _ => None,
        })
        .collect()
}

#[test]
fn an_application_party_read_waits_for_the_preceding_commit() {
    use core::engine::{application, party};
    use core::reads::{Read, Reader};
    use skein_lib::ReplyTo;
    const REPLY: Token = Token::new(991);
    let mut driver = admission_support::report(9406);
    let (task, attempt) = run(&driver);
    let (now, wall) = driver.clocks();
    driver.set_clock(now, wall);
    driver.manual = true;
    driver.commits.clear();
    driver.released.clear();
    driver.offer(turn(task, attempt));
    driver.collect();
    assert_eq!(driver.commits.len(), 1, "one commit precedes the read");
    driver.offer(root::Event::Engine(core::engine::Event::Party(party::In::Read {
        reader: Reader::Application { reply: ReplyTo::new(REPLY), party: 1 },
        read: Read::Task { task },
    })));
    driver.collect();
    assert!(
        !driver.released.iter().any(|request| matches!(
            request,
            root::Request::Deliver(root::Delivery::EngineApplication(application::Out::Read { .. }))
        )),
        "application read is still held"
    );
    driver.commit_one();
    driver.collect();
    let mut answers = driver.released.iter().filter_map(|request| {
        if let root::Request::Deliver(root::Delivery::EngineApplication(application::Out::Read {
            reply, answer, ..
        })) = request
        {
            Some((reply, answer))
        } else {
            None
        }
    });
    let Some((reply, answer)) = answers.next() else { panic!("one application answer after the commit") };
    assert_eq!(*reply, ReplyTo::new(REPLY));
    let core::reads::Answer::Document(document) = answer.as_ref() else { panic!("visible task answered") };
    let core::documents::Document::Task(document) = document.as_ref() else { panic!("task document") };
    assert_eq!(document.chip.number, task);
    assert!(answers.next().is_none());
    driver.drain();
}
