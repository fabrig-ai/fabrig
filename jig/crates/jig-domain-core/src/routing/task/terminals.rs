//! Task acknowledgements, holdings, and keyed terminals
//! (jig/docs/design/domain/engine/vocabulary.md, 1.4).

use crate::vocabulary::connector_ask;
use crate::{
    CallPart, Core, CoreRecord, Held, Key, Limits, LinkNow, Now, PersonTaskRoute, Record, Request, SentRoute, Write,
    routing::{
        children::append_people,
        flight::{Flight, Internal},
        run::calls::call_decision,
    },
};
use alloc::boxed::Box;
use jig_domain_contract as contract;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo};

pub(crate) fn lifted(core: &mut Core, env: &Env<Limits>, reply_to: ReplyTo, released: u32, out: &mut Queue<Request>) {
    let token = reply_to.into_token();
    let Some(Flight::PersonTask { request, route: PersonTaskRoute::Lift(hold) }) = core.land_task(token) else {
        return;
    };
    append_people(
        core,
        env,
        people::Event::Decided { request, outcome: people::Outcome::Lifted { hold, released } },
        out,
    );
}

pub(crate) fn released(core: &mut Core, env: &Env<Limits>, revision: u32, out: &mut Queue<Request>) {
    core.release_revision(env, revision, out);
}

pub(crate) fn erase(key: tasks::Key, out: &mut Queue<Request>) {
    out.push(Request::Write(Write::Erase(Key::Tasks(key))));
}

pub(crate) fn relay(core: &mut Core, env: &Env<Limits>, task: u64, out: &mut Queue<Request>) {
    let Some(relay) = crate::effects::relays::next(core, task, env.limits.tasks.run_inbox) else { return };
    out.push(Request::Held(Box::new(relay)));
}

pub(crate) fn resolve_uncertain(core: &mut Core, entry: u64, again: bool, out: &mut Queue<Request>) {
    for connector in &core.connector_recipients.effects {
        out.push(connector_ask(*connector, contract::Ask::Effects(contract::effects::Ask::Resolve { entry, again })));
    }
}

pub(crate) fn sent(
    core: &mut Core,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    task: u64,
    word: tasks::Word,
    out: &mut Queue<Request>,
) {
    let request = reply_to.into_token();
    match core.sent(request, task, &word, env.limits.tasks.inbox_messages, env.limits.tasks.tasks) {
        SentRoute::Call { request, key, message } => {
            call_decision(core, out, ReplyTo::new(request), key, CallPart::Sent { message });
        }
        SentRoute::Stale => {}
        SentRoute::Person(event) => append_people(core, env, *event, out),
    }
}

pub(crate) fn stop(task: u64, attempt: u64, out: &mut Queue<Request>) {
    out.push(Request::Held(Box::new(Held::StopRun { task, attempt })));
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
    out: &mut Queue<Request>,
) {
    let mut entries = List::with_capacity(u32::try_from(holdings.len()).expect("bounded task holdings"));
    for holding in holdings {
        match holding {
            tasks::Holding::Write { resource, .. } => {
                let Some(entry) = crate::fresh(&mut core.counters, crate::Family::ConnectorRow) else {
                    let mut follow = Queue::uncapped();
                    crate::routing::step::step_tasks(
                        core,
                        env,
                        tasks::Event::Hold { task, why: tasks::Hold::Budget },
                        &mut follow,
                    );
                    for _ in 0..follow.len() {
                        pending.push(follow.pop().expect("taking budget output count"));
                    }
                    return;
                };
                entries.push((resource, entry)).expect("one outbox entry per write holding");
            }
            tasks::Holding::Slot { .. } => {}
        }
    }
    for (resource, entry) in entries.into_boxed() {
        out.push(connector_ask(
            resource.connector,
            contract::Ask::Resources(contract::resources::Ask::Hold { task, resource, entry }),
        ));
    }
}

pub(crate) fn end_topic(task: u64, subscription: u64, connector: u16, out: &mut Queue<Request>) {
    out.push(connector_ask(connector, contract::Ask::Topics(contract::topics::Ask::Ended { task, subscription })));
}

pub(crate) fn writer_waiting(
    core: &mut Core,
    env: &Env<Limits>,
    task: u64,
    pending: &mut Queue<tasks::Request>,
    out: &mut Queue<Request>,
) {
    if core.claiming.remove(&task).is_some() {
        crate::routing::run::briefs::release(core, task, out);
        core.restore_replaced_proof(task);
        out.push(Request::Now(Box::new(Now::DropAssignment { task })));
        let mut follow = Queue::uncapped();
        let event = crate::routing::run::preparation::preparation_failure(
            task,
            jig_domain_brief::GatherFailure {
                fate: jig_domain_brief::GatherFate::Capacity,
                section: b"claim",
                words: Box::from(b"refused".as_slice()),
            },
            out,
        );
        crate::routing::step::step_tasks(core, env, event, &mut follow);
        for _ in 0..follow.len() {
            pending.push(follow.pop().expect("writer wait output count"));
        }
    }
}

pub(crate) fn acknowledged(
    core: &mut Core,
    reply_to: ReplyTo,
    task: u64,
    attempt: u64,
    parked: bool,
    out: &mut Queue<Request>,
) {
    let token = reply_to.into_token();
    match core.land_task(token) {
        Some(Flight::Internal(Internal::Acknowledge)) => {}
        Some(_) | None => out.push(Request::Now(Box::new(Now::Link(LinkNow::DropPayload { payload: token })))),
    }
    if let Some(proof) = core.proofs.get_mut(&task) {
        if let Some(terminal) = &mut proof.terminal {
            if parked {
                terminal.end = tasks::End::Parked;
            }
            out.push(Request::Write(Write::Save(Record::Core(CoreRecord::Terminal(terminal.clone())))));
        }
        out.push(Request::Write(Write::Save(Record::Core(CoreRecord::RunProof(proof.clone())))));
    }
    out.push(Request::Held(Box::new(Held::TaskTerminalAcknowledged { task, attempt })));
    let lost = core.tasks.lost_writes(task, attempt);
    for &connector in core.connector_recipients.resources.as_ref() {
        let mut resources = List::with_capacity(u32::try_from(lost.len()).expect("bounded lost names"));
        for name in &lost {
            if name.connector == connector {
                resources.push(name.clone()).expect("one name per lost writer");
            }
        }
        out.push(connector_ask(
            connector,
            contract::Ask::Resources(contract::resources::Ask::Lost {
                task,
                attempt,
                resources: resources.into_boxed(),
            }),
        ));
    }
}

pub(crate) fn turn_acknowledged(
    reply_to: ReplyTo,
    task: u64,
    attempt: u64,
    turn: u32,
    accepted: tasks::Accepted,
    out: &mut Queue<Request>,
) {
    out.push(Request::Now(Box::new(Now::Link(LinkNow::AcceptedTurn {
        payload: reply_to.into_token(),
        task,
        attempt,
        turn,
        accepted,
    }))));
}
