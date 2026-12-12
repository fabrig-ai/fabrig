//! Task acknowledgements, holdings, and keyed terminals
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::engine::Request;
use crate::engine::hosts::HostWork;
use crate::{
    CallPart, Core, CoreRecord, Key, Limits, Output, PersonTaskRoute, Record, SentRoute, Write,
    routing::{children::append_people, flight::Flight, run::calls::call_decision},
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo};

pub(crate) fn lifted(core: &mut Core, env: &Env<Limits>, reply_to: ReplyTo, released: u32, out: &mut Queue<Output>) {
    let token = reply_to.into_token();
    let Some(Flight::PersonTask { request, route: PersonTaskRoute::Lift(hold) }) = core.flights.land_task(token) else {
        return;
    };
    append_people(
        core,
        env,
        people::Event::Decided { request, outcome: people::Outcome::Lifted { hold, released } },
        out,
    );
}

pub(crate) fn released(core: &mut Core, env: &Env<Limits>, revision: u32, out: &mut Queue<Output>) {
    core.release_revision(env, revision, out);
}

pub(crate) fn erase(key: tasks::Key, out: &mut Queue<Output>) {
    out.push(Output::Port(Request::Write(Write::Erase(Key::Tasks(key)))));
}

pub(crate) fn relay(core: &mut Core, env: &Env<Limits>, task: u64, out: &mut Queue<Output>) {
    let Some(relay) = crate::effects::relays::next(core, task, env.limits.tasks.run_inbox) else { return };
    out.push(Output::Host(relay));
}

pub(crate) fn resolve_uncertain(core: &mut Core, entry: u64, again: bool, out: &mut Queue<Output>) {
    for connector in core.config.effect_recipients() {
        out.push(Output::Port(Request::Ask(
            contract::Connector(*connector),
            contract::Ask::Effects(contract::effects::Ask::Resolve { entry, again }),
        )));
    }
}

pub(crate) fn sent(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    task: u64,
    word: tasks::Word,
    out: &mut Queue<Output>,
) {
    let request = reply_to.into_token();
    let passed = if let Some(passed) = word.passed {
        Some(crate::MessagePass {
            addressed: passed.task,
            reader: crate::admission::messages::reader(core, task, passed),
            question: word.kind == tasks::MessageKind::Question,
        })
    } else {
        None
    };
    match core.sent(request, task, &word, env.limits.tasks.inbox_messages, env.limits.tasks.tasks) {
        SentRoute::Call { request, key, message } => {
            call_decision(
                core,
                out,
                ReplyTo::new(request),
                key,
                CallPart::Sent { message, deferred: false, passed, subject: None },
            );
        }
        SentRoute::Stale => {}
        SentRoute::Person(event) => append_people(core, env, *event, out),
    }
}

pub(crate) fn deferred(
    core: &mut Core,
    reply_to: ReplyTo,
    message: u64,
    subject: Option<Box<[u8]>>,
    out: &mut Queue<Output>,
) {
    if let Some(Flight::Call { request, route: crate::RoutedCall::Message(key), .. }) =
        core.flights.land_task(reply_to.into_token())
    {
        call_decision(
            core,
            out,
            ReplyTo::new(request),
            key,
            // The question mark is left off a subject acknowledgement, so a reader
            // that drops `subject` renders the numbered sent answer.
            CallPart::Sent { message, deferred: subject.is_none(), passed: None, subject },
        );
    }
}

pub(crate) fn stop(task: u64, attempt: u64, out: &mut Queue<Output>) {
    out.push(Output::Host(HostWork::StopRun { task, attempt }));
}

pub(crate) fn restore_refused(core: &mut Core) {
    core.start_collect_failure();
    assert!(core.start_failure().is_some(), "tasks refusal names its fit");
}

pub(crate) fn taken(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    holdings: Box<[tasks::Holding]>,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let mut entries = List::with_capacity(u32::try_from(holdings.len()).expect("bounded task holdings"));
    for holding in &holdings {
        match holding {
            tasks::Holding::Write { .. } => {
                let Some(entry) = crate::fresh(&mut core.counters, crate::Family::ConnectorRow) else {
                    for held in holdings {
                        let resource = match held {
                            tasks::Holding::Write { resource, .. } | tasks::Holding::Slot { pool: resource, .. } => {
                                resource
                            }
                        };
                        hold_taken(core, task, resource, out);
                    }
                    let mut follow = Queue::uncapped();
                    crate::routing::step::step_tasks(
                        core,
                        env,
                        tasks::Event::HoldTask { task, why: tasks::Hold::Budget },
                        &mut follow,
                    );
                    for _ in 0..follow.len() {
                        pending.push(follow.pop().expect("taking budget output count"));
                    }
                    return;
                };
                entries.push(entry).expect("one outbox entry per write holding");
            }
            tasks::Holding::Slot { .. } => {}
        }
    }
    let mut entries = entries.into_boxed().into_iter();
    for holding in holdings {
        match holding {
            tasks::Holding::Write { resource, .. } => {
                let entry = entries.next().expect("one numbered entry per write holding");
                let context = core.tasks.task_context(task).expect("taking a hold has a live task");
                resource_notice(
                    out,
                    resource.connector,
                    contract::resources::Ask::Hold { task, resource, entry, context },
                );
            }
            tasks::Holding::Slot { pool: resource, .. } => {
                hold_taken(core, task, resource, out);
            }
        }
    }
}

fn hold_taken(core: &Core, task: u64, resource: contract::resources::Name, out: &mut Queue<Output>) {
    let context = core.tasks.task_context(task).expect("taking a hold has a live task");
    resource_notice(out, resource.connector, contract::resources::Ask::HoldTaken { task, resource, context });
}

pub(crate) fn resource_notice(out: &mut Queue<Output>, connector: u16, ask: contract::resources::Ask) {
    out.push(Output::Port(Request::Ask(contract::Connector(connector), contract::Ask::Resources(ask))));
}

pub(crate) fn end_topic(task: u64, subscription: u64, connector: u16, out: &mut Queue<Output>) {
    out.push(Output::Port(Request::Ask(
        contract::Connector(connector),
        contract::Ask::Topics(contract::topics::Ask::Ended { task, subscription }),
    )));
}

pub(crate) fn claim_failed(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    problem: Option<tasks::Problem>,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    use crate::routing::run::{claim, preparation};

    claim::discard(core, task, out);
    let event = match problem {
        Some(problem) if problem.why == tasks::Refusal::Holds && problem.capacity.is_none() => {
            preparation::effects_hold(task, Box::from(b"The claim's writes were refused".as_slice()))
        }
        Some(_) | None => preparation::preparation_failure(task, claim::failure(), out),
    };
    super::follow(core, env, event, pending);
}

pub(crate) fn acknowledged(
    core: &mut Core,
    reply_to: ReplyTo,
    task: u64,
    attempt: u64,
    parked: bool,
    out: &mut Queue<Output>,
) {
    let token = reply_to.into_token();
    let _flight = core.flights.land_task(token);
    if let Some(proof) = core.runs.proof_mut(task) {
        if proof.attempt == attempt {
            proof.holding_offers = Box::new([]);
        }
        if let Some(terminal) = &mut proof.terminal {
            if parked {
                terminal.end = tasks::End::Parked;
            }
            out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::Terminal(
                terminal.as_ref().clone(),
            ))))));
        }
        out.push(Output::Port(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone()))))));
    }
    out.push(Output::Host(HostWork::TaskTerminalAcknowledged { task, attempt }));
    let lost = core.tasks.lost_writes(task, attempt);
    for &connector in core.config.resource_recipients() {
        let mut resources = List::with_capacity(u32::try_from(lost.len()).expect("bounded lost names"));
        for name in &lost {
            if name.connector == connector {
                resources.push(name.clone()).expect("one name per lost writer");
            }
        }
        out.push(Output::Port(Request::Ask(
            contract::Connector(connector),
            contract::Ask::Resources(contract::resources::Ask::Lost {
                task,
                attempt,
                resources: resources.into_boxed(),
            }),
        )));
    }
}
