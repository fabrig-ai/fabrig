//! Connector waits on an agent task.
use super::{SINCE, document_matching_line, make_batch, pair, restore};
use crate::tests::*;
use crate::{Bound, ReportRefusal, Unbounded, Wait, WaitKind, WaitObject};
use contract::procedures::{Ask, Up};

const REPORTER: u16 = 1;
const OTHER_CONNECTOR: u16 = 2;
const AGENT: u64 = 1;
const BLOCKING: u64 = 2; // The live delegate when the fixture has one.
const REQUESTER: u64 = 1;
const SUBSCRIPTION: u64 = 3;
const TOPIC: u64 = 4;
const STEP: u32 = 1;
const ATTEMPT: u64 = 1;
const TOO_MANY: u32 = 5; // One past the four waits per report.

fn agent(topic_owner: Option<u16>, delegate: bool) -> (Core, Env<Limits>) {
    let (mut core, limits) = if delegate {
        pair()
    } else {
        let (mut core, limits) = tree_core();
        let row = new_row(&core, AGENT, tasks::Funder::Period { project: 1, period: 1 }, None);
        make_batch(&mut core, &limits, tasks::Party::Person(REQUESTER), Box::new([row]));
        (core, limits)
    };
    if let Some(connector) = topic_owner {
        send_task(
            &mut core,
            &limits,
            tasks::Event::SubscribeTopic {
                reply_to: ReplyTo::new(Token::new(SUBSCRIPTION)),
                task: AGENT,
                subscription: tasks::Subscription {
                    number: SUBSCRIPTION,
                    kind: tasks::SubscriptionKind::Topic { connector, topic: TOPIC },
                },
            },
        );
    }
    let env = Env { now: Time::ZERO, wall: SINCE, limits };
    (core, env)
}

fn activity(core: &mut Core, env: &Env<Limits>, active: tasks::Active) {
    let mut row = core.tasks.task(AGENT).expect("agent task").clone();
    row.phase = tasks::Phase::Active(active);
    if let tasks::Active::Running { attempt } = active {
        row.attempt = attempt;
        row.run_mut().expect("agent run").run_since = Some(env.wall);
    }
    let rows = match core.tasks.task(BLOCKING) {
        Some(delegate) => Box::<[tasks::TaskRecord]>::from([row, delegate.clone()]),
        None => Box::new([row]),
    };
    restore(core, &env.limits, rows);
}

fn object() -> WaitObject {
    WaitObject::Procedure { step: STEP, things: List::with_capacity(0) }
}

fn reported() -> Reported {
    Reported {
        kind: WaitKind::Step,
        object: object(),
        since: SINCE,
        bound: ReportedBound::None(Unbounded::Behind(BLOCKING)),
    }
}

fn send(core: &mut Core, env: &Env<Limits>, waits: Box<[Reported]>) -> Box<[Output]> {
    let up = Up::Waits { task: AGENT, waits: List::from_boxed(waits) };
    connector_step(core, env, REPORTER, contract::Up::Procedures(up)).into_boxed()
}

fn checked_wait(wait: &Wait) {
    assert_eq!(wait.task, AGENT);
    assert_eq!(wait.kind, WaitKind::Step);
    assert_eq!(wait.object, object());
    assert_eq!(wait.since, SINCE);
    assert_eq!(wait.bound, Bound::None(Unbounded::Behind(BLOCKING)));
}

fn document(core: &Core, env: &Env<Limits>) -> Task {
    document_matching_line(core, &env.limits, core.tasks.task(AGENT).expect("agent task"))
}

#[test]
fn a_parked_agent_lists_the_report_before_its_delegate() {
    let (mut core, env) = agent(Some(REPORTER), true);
    activity(&mut core, &env, tasks::Active::Idle);
    drop(send(&mut core, &env, Box::new([reported()])));

    let doc = document(&core, &env);
    let [report, delegate] = doc.waits.as_slice() else { panic!("report and delegate: {:?}", doc.waits) };
    checked_wait(report);
    assert_eq!(delegate.kind, WaitKind::Delegate);
    assert_eq!(delegate.object, WaitObject::Task(BLOCKING));
    assert_eq!(doc.wait.as_ref(), Some(report));
    assert_eq!(doc.waits_on, WaitsOn::Nothing);
}

/// A parked agent lists its dependency, then the report it was sent, then its live delegate: a
/// relayed answer a sibling holds sits among the reports, ahead of the producer it delegated to.
#[test]
fn a_parked_agents_waits_are_listed_dependency_then_report_then_delegate() {
    const DEPENDENCY: u64 = 3;
    for (depends, reports, expected) in [
        (true, true, &[WaitKind::Dependency, WaitKind::Step, WaitKind::Delegate][..]),
        (true, false, &[WaitKind::Dependency, WaitKind::Delegate]),
        (false, true, &[WaitKind::Step, WaitKind::Delegate]),
        (false, false, &[WaitKind::Delegate]),
    ] {
        let (mut core, env) = agent(Some(REPORTER), true);
        let other = new_row(&core, DEPENDENCY, tasks::Funder::Period { project: 1, period: 1 }, None);
        make_batch(&mut core, &env.limits, tasks::Party::Person(REQUESTER), Box::new([other]));
        activity(&mut core, &env, tasks::Active::Idle);
        if depends {
            let mut row = core.tasks.task(AGENT).expect("agent task").clone();
            row.dependencies = Box::new([DEPENDENCY]);
            row.waiting_on = Box::new([DEPENDENCY]);
            let delegate = core.tasks.task(BLOCKING).expect("delegate").clone();
            restore(&mut core, &env.limits, Box::new([row, delegate]));
        }
        if reports {
            drop(send(&mut core, &env, Box::new([reported()])));
        }
        let doc = document(&core, &env);
        let waits = doc.waits.as_slice();
        assert_eq!(waits.len(), expected.len(), "dependency {depends}, report {reports}: {waits:?}");
        for (wait, kind) in waits.iter().zip(expected) {
            assert_eq!(wait.kind, *kind, "dependency {depends}, report {reports}: {waits:?}");
        }
        assert_eq!(doc.wait.as_ref(), waits.first(), "the first wait leads");
    }
}

#[test]
fn a_topic_report_does_not_send_agent_wait_facts() {
    let (mut core, env) = agent(Some(REPORTER), false);
    activity(&mut core, &env, tasks::Active::Idle);

    let out = send(&mut core, &env, Box::new([reported()]));
    assert!(out.is_empty(), "a topic is not a read of the agent's waits: {out:?}");
}

#[test]
fn a_working_agent_keeps_the_report_until_it_parks() {
    let (mut core, env) = agent(Some(REPORTER), false);
    activity(&mut core, &env, tasks::Active::Running { attempt: ATTEMPT });
    drop(send(&mut core, &env, Box::new([reported()])));

    let working = document(&core, &env);
    assert!(working.waits.is_empty());
    assert_eq!(working.wait, None);
    assert_eq!(working.waits_on, WaitsOn::Nothing);

    activity(&mut core, &env, tasks::Active::Idle);
    let parked = document(&core, &env);
    let [report] = parked.waits.as_slice() else { panic!("report instead of news: {:?}", parked.waits) };
    checked_wait(report);
    assert_eq!(parked.wait.as_ref(), Some(report));
    assert_eq!(parked.waits_on, WaitsOn::Nothing);
}

#[test]
fn an_empty_report_returns_a_parked_agent_to_news() {
    let (mut core, env) = agent(Some(REPORTER), false);
    activity(&mut core, &env, tasks::Active::Idle);
    drop(send(&mut core, &env, Box::new([reported()])));
    drop(send(&mut core, &env, Box::new([])));

    let doc = document(&core, &env);
    let [news] = doc.waits.as_slice() else { panic!("only news: {:?}", doc.waits) };
    assert_eq!(news.kind, WaitKind::News);
    assert_eq!(doc.wait.as_ref(), Some(news));
    assert_eq!(doc.waits_on, WaitsOn::News);
}

fn end(core: &mut Core, env: &Env<Limits>) {
    drop(step(
        core,
        env,
        CoreEvent::Tasks(tasks::Event::Cancel {
            by: tasks::Party::Person(REQUESTER),
            reply_to: ReplyTo::new(Token::new(AGENT)),
            operation: tasks::Cancel { task: AGENT, reason: Box::new([]), grace: None, message: None },
        }),
    ));
    for number in Box::<[u16]>::from(core.config.connectors()) {
        drop(connector_step(core, env, number, contract::Up::Effects(contract::effects::Up::Closed { task: AGENT })));
    }
    drop(connector_step(core, env, REPORTER, contract::Up::Effects(contract::effects::Up::Released { task: AGENT })));
}

#[test]
fn ending_an_agent_drops_its_memory_only_wait_report() {
    let (mut core, env) = agent(Some(REPORTER), false);
    drop(send(&mut core, &env, Box::new([reported()])));
    end(&mut core, &env);

    assert!(!core.waits.reports().contains_key(&AGENT), "ended task's report occupies a slot");
}

fn refused(outputs: &[Output], expected: ReportRefusal) {
    let [
        Output::Port(Request::Ask(
            contract::Connector(REPORTER),
            contract::Ask::Procedures(Ask::WaitsRefused { task: AGENT, why }),
        )),
    ] = outputs
    else {
        panic!("one refusal for the reporting connector: {outputs:?}");
    };
    assert_eq!(*why, expected);
}

#[test]
fn reports_need_a_topic_of_the_reporting_connector() {
    for topic_owner in [None, Some(OTHER_CONNECTOR)] {
        let (mut core, env) = agent(topic_owner, false);
        let out = send(&mut core, &env, Box::new([reported()]));
        refused(&out, ReportRefusal::NotProcedure);
        assert!(!core.waits.reports().contains_key(&AGENT));
    }
}

#[test]
fn a_topic_cannot_authorize_reporting_on_another_connectors_procedure() {
    let (mut core, env) = agent(Some(REPORTER), false);
    let mut row = core.tasks.task(AGENT).expect("task holding the topic").clone();
    row.part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: OTHER_CONNECTOR, code: STEP });
    restore(&mut core, &env.limits, Box::new([row]));

    let out = send(&mut core, &env, Box::new([reported()]));
    refused(&out, ReportRefusal::WrongConnector);
}

#[test]
fn an_ended_agent_refuses_a_late_wait_report() {
    let (mut core, env) = agent(Some(REPORTER), false);
    end(&mut core, &env);

    let out = send(&mut core, &env, Box::new([reported()]));
    refused(&out, ReportRefusal::NotLive);
}

#[test]
fn an_oversized_agent_report_leaves_the_previous_report_intact() {
    let (mut core, env) = agent(Some(REPORTER), false);
    let previous = reported();
    drop(send(&mut core, &env, Box::new([previous.clone()])));
    let mut wait = reported();
    wait.kind = WaitKind::Room;
    let mut excess = List::allocated(TOO_MANY);
    for _ in 0..TOO_MANY {
        excess.push(wait.clone()).expect("one slot per reported wait");
    }
    let out = send(&mut core, &env, excess.into_boxed());

    refused(&out, ReportRefusal::TooManyWaits);
    let kept = core.waits.reports().get(&AGENT).expect("the previous report stands");
    assert_eq!(kept.as_ref(), &[previous]);
    assert_eq!(core.wait_floor(WaitKind::Room), None);
}
