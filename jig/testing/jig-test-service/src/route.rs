//! Exhaustive routing of the root's journal, with values kept in their owners (service.md, 4).
use crate::{Engine, PartyOutput, clients, stop};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_host as host;
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_lib::Token;

pub(super) fn request(engine: &mut Engine, request: root::Request) {
    match request {
        root::Request::Workers(workers) => {
            if let Some(component) = &mut engine.workers {
                component.down(
                    engine.env.now,
                    jig_protocol_engine_workers::Event::Workers(workers),
                    &mut engine.events,
                );
            }
        }
        root::Request::StoreCatalogue { names } => engine.store.catalogue(names),
        root::Request::ClientsCatalogue { models } => {
            if let Some(clients) = &mut engine.clients {
                clients.catalogue(models);
            }
        }
        root::Request::Commit { number, writes } => {
            if let Some(clients) = &mut engine.clients {
                clients.commit(number, &writes);
            }
            crate::store::request(
                engine,
                jig_test_store::StoreOut::Commit { number, writes: crate::store::writes(writes) },
            );
        }

        root::Request::Deliver(delivery) => deliver(engine, delivery),
        root::Request::Now(now) => immediate(engine, now),
        root::Request::Busy { event } => {
            if let Some(drain) = &mut engine.drain {
                drain.busy.push(event);
            } else {
                engine.outputs.push(PartyOutput::Busy(event));
            }
        }
        root::Request::ReadResult { channel, payload, outcome } => {
            engine.events.push(crate::tools::result(channel, payload, &outcome));
        }
        root::Request::Stop => stop::invalid_restore(engine),
    }
}

fn deliver(engine: &mut Engine, delivery: root::Delivery) {
    match delivery {
        root::Delivery::Resume(_) | root::Delivery::Connector(..) | root::Delivery::Hosting(_) => {
            unreachable!("the root resumes its own start continuation")
        }
        root::Delivery::ProjectMade { .. } => {}

        root::Delivery::System { connector: number, call } => {
            let event = system(engine, number).answer(call);
            engine.events.push(root::Event::Connector { number, event: connector::Event::System(event) });
        }
        root::Delivery::LostRead { connector, resource, call, .. } => {
            let event = system(engine, connector).answer(call);
            engine.events.push(root::Event::WriterRead { connector, resource, event });
        }
        root::Delivery::Projection { connector, feed } => {
            if feed.closing {
                engine.events.push(root::Event::connector_up(
                    connector,
                    jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
                ));
            }
        }
        root::Delivery::Procedure { .. } => stop::unavailable(engine, b"procedures"),
        root::Delivery::Core(held) => core_held(engine, held),
        root::Delivery::Store(out) => crate::store::request(engine, jig_test_store::StoreOut::Engine(out)),
        root::Delivery::ConnectorLoad { number, after } => {
            crate::store::request(engine, jig_test_store::StoreOut::ConnectorLoad { number, after });
        }
        held @ (root::Delivery::ApplicationDocument { .. }
        | root::Delivery::ApplicationRead { .. }
        | root::Delivery::Application { .. }) => {
            if let Some(clients) = &mut engine.clients {
                clients.down(clients::application(held).expect("application output"));
            } else {
                engine.outputs.push(PartyOutput::Held(held));
            }
        }
        root::Delivery::Link { channel, down } => {
            if let jig_domain_host::LinkDown::Relayed { call, .. } = &down {
                engine.tools.forget_name(call);
            }
            if let Some(workers) = &mut engine.workers {
                workers.send(engine.env.now, channel, down, &engine.values, &mut engine.events);
            }
        }
        root::Delivery::AssignedJob { channel, job, items } => {
            let parts: Box<[jig_protocol_worker_wire::Part]> = match items {
                Some(bytes) => Box::new([jig_protocol_worker_wire::Part {
                    token: job.workspace.as_ref().expect("job workspace items have a workspace").items,
                    bytes,
                }]),
                None => Box::new([]),
            };
            let values = engine.values.grants(&job.grants, engine.env.now);
            if let Some(workers) = &mut engine.workers {
                workers.down(
                    engine.env.now,
                    jig_protocol_engine_workers::Event::Down {
                        channel,
                        down: jig_domain_host::LinkDown::AssignJob { job },
                        parts,
                        values,
                    },
                    &mut engine.events,
                );
            }
        }
        root::Delivery::Assigned { channel, assignment } => {
            if let Some(workers) = &mut engine.workers {
                workers.assignment(engine.env.now, channel, assignment, &engine.values, &mut engine.events);
            }
        }
        root::Delivery::CallBusy { channel, task, attempt, name } => {
            engine.tools.forget_name(&name);
            send_host(engine, channel, relay_record(task, attempt, name, host::Relayed::Busy));
        }
        root::Delivery::Message { channel, task, attempt, word } => {
            send_host(engine, channel, message_record(task, attempt, &word));
        }
        root::Delivery::CallAnswer { channel, task, attempt, name, call, .. } => match call.answer {
            core::SettledAnswer::Host { error, body } => {
                engine.tools.forget_name(&name);
                send_host(
                    engine,
                    channel,
                    relay_record(task, attempt, name, host::Relayed::Answer { error, text: body }),
                );
            }
            core::SettledAnswer::Delivery { .. } => stop::unavailable(engine, b"workers"),
        },
    }
}

fn send_host(engine: &mut Engine, channel: Token, down: host::LinkDown) {
    if let Some(workers) = &mut engine.workers {
        workers.send(engine.env.now, channel, down, &engine.values, &mut engine.events);
    }
}

fn message_record(task: u64, attempt: u64, word: &jig_domain_tasks::Word) -> host::LinkDown {
    host::LinkDown::Message {
        run: Token::new(task),
        attempt: Token::new(attempt),
        name: Token::new(word.number),
        sender: word.from.sender(),
        finish_requested: jig_domain_tasks::finish_requested(word),
        words: jig_protocol_tools::words(word),
    }
}

fn relay_record(task: u64, attempt: u64, call: Box<[u8]>, answer: host::Relayed) -> host::LinkDown {
    host::LinkDown::Relayed { run: Token::new(task), attempt: Token::new(attempt), call, answer }
}

pub(super) fn system(engine: &mut Engine, number: u16) -> &mut crate::system::System {
    let index = usize::from(number.checked_sub(1).expect("connector numbers start at one"));
    engine.systems.get_mut(index).expect("the test application owns two connectors")
}

fn immediate(engine: &mut Engine, now: core::Now) {
    match now {
        // Configuration is parsed whole; inactive account components receive no requests.
        core::Now::Account(request) => {
            if let Some(accounts) = &mut engine.accounts {
                accounts.request(request);
            }
        }
        value @ (core::Now::SignInRefused { .. } | core::Now::WatchRefused { .. } | core::Now::RunText { .. }) => {
            if let Some(clients) = &mut engine.clients {
                let event = clients::immediate(value, &mut engine.admission).expect("immediate client output");
                clients.down(event);
            } else {
                engine.outputs.push(PartyOutput::Now(value));
            }
        }
        core::Now::Call { to, run, attempt, call } => engine.events.push(engine.tools.decode(to, run, attempt, &call)),
        value @ core::Now::PersonAnswer { .. } => engine.outputs.push(PartyOutput::Now(value)),
        core::Now::SettingsAnswer { to, key, answer } => {
            if let Some(event) = engine.tools.settings_answer(to, key, &answer) {
                engine.events.push(event);
            }
        }
        core::Now::ProposalRead { to, key, answer } => {
            if let Some(event) = engine.tools.proposal_read(to, key, &answer) {
                engine.events.push(event);
            }
        }
        core::Now::EffectAnswer { to, key, part } => {
            if let Some(event) = engine.tools.render(to, key, &part, false) {
                engine.events.push(event);
            }
        }
        core::Now::RelayBusy { channel, run, attempt, call } => {
            if let Some(workers) = &mut engine.workers {
                workers.send(
                    engine.env.now,
                    channel,
                    jig_domain_host::LinkDown::Relayed { run, attempt, call, answer: jig_domain_host::Relayed::Busy },
                    &engine.values,
                    &mut engine.events,
                );
            }
        }
        core::Now::DropCall { call } => {
            engine.tools.forget_name(&call.name);
        }
        core::Now::TaskRead { key, .. }
        | core::Now::NoteBusy { key, .. }
        | core::Now::SettledCallRefused { key, .. } => engine.tools.forget(key),
        core::Now::CallBusy { .. }
        | core::Now::Link(core::LinkNow::Relayed { .. })
        | core::Now::Undelivered { .. }
        | core::Now::NotesIndexed { .. }
        | core::Now::NotesRecalled { .. }
        | core::Now::NotesRefused { .. } => stop::unavailable(engine, b"accounts"),
        core::Now::Link(
            core::LinkNow::Asked { .. }
            | core::LinkNow::DropPayload { .. }
            | core::LinkNow::PartPayload { .. }
            | core::LinkNow::TurnPayload { .. }
            | core::LinkNow::AnswerPayload { .. }
            | core::LinkNow::AcceptedTurn { .. }
            | core::LinkNow::RefusedPayload { .. },
        )
        | core::Now::Ask { .. }
        | core::Now::DropAssignment { .. }
        | core::Now::BriefFailed { .. }
        | core::Now::PartBusy { .. }
        | core::Now::RestoreRefused => stop::invalid_restore(engine),
        core::Now::RecipesMoved { .. } | core::Now::ProjectChartersRefused { .. } => {}
    }
}

fn core_held(engine: &mut Engine, held: core::Held) {
    if let core::Held::PublicWait { .. } = held {
        unreachable!("the root consumes its durability callbacks");
    } else if let core::Held::ReadUsage { .. }
    | core::Held::ReadList { .. }
    | core::Held::Sources { .. }
    | core::Held::PauseWorker { .. }
    | core::Held::CheckSource { .. }
    | core::Held::SignOutSource { .. } = held
    {
        unreachable!("link translates host-wide source commands")
    } else if let core::Held::Drained = held {
        stop::drained(engine);
    } else if let core::Held::Store(_) = held {
        unreachable!("store loads cross the engine port (jig/docs/design/domain/engine/vocabulary.md, 2.4)")
    } else if let held @ (core::Held::PublicRead { .. }
    | core::Held::Read { .. }
    | core::Held::Delivery { .. }
    | core::Held::WatchEnded { .. }
    | core::Held::PeopleReply { .. }
    | core::Held::CarriedUnused { .. }) = held
    {
        if let Some(client) = &mut engine.clients {
            client.down(clients::to_component(held).expect("clients output"));
        } else {
            engine.outputs.push(PartyOutput::Held(root::Delivery::Core(held)));
        }
    } else if let core::Held::NeedArrived { .. } | core::Held::Restarting { .. } = held {
    } else if let held @ (core::Held::Acted { .. } | core::Held::Result { .. } | core::Held::SourceSignedOut { .. }) =
        held
    {
        engine.outputs.push(PartyOutput::Held(root::Delivery::Core(held)));
    } else if let core::Held::PartBusy { channel, run, attempt, part } = held {
        if let Some(workers) = &mut engine.workers {
            workers.down(
                engine.env.now,
                jig_protocol_engine_workers::Event::PartBusy { channel, run, attempt, part },
                &mut engine.events,
            );
        }
    } else if let core::Held::TurnBusy { channel, run, attempt, turn } = held {
        if let Some(workers) = &mut engine.workers {
            workers.down(
                engine.env.now,
                jig_protocol_engine_workers::Event::TurnBusy { channel, run, attempt, turn },
                &mut engine.events,
            );
        }
    } else if let core::Held::Refuse { channel, .. } = held {
        if let Some(workers) = &mut engine.workers {
            workers.down(
                engine.env.now,
                jig_protocol_engine_workers::Event::NotAdmitted { channel, text: b"not admitted".as_slice().into() },
                &mut engine.events,
            );
        }
    } else if let core::Held::CallAnswer { to, key, part } = held {
        if let Some(event) = engine.tools.render(to, key, &part, true) {
            engine.events.push(event);
        }
    } else if let core::Held::Assign { .. }
    | core::Held::Grant { .. }
    | core::Held::Relayed { .. }
    | core::Held::Inbound { .. }
    | core::Held::Relay { .. }
    | core::Held::Acknowledge { .. }
    | core::Held::TaskTerminalAcknowledged { .. }
    | core::Held::TaskPartKept { .. }
    | core::Held::AcknowledgePart { .. }
    | core::Held::TaskTurnKept { .. }
    | core::Held::AcknowledgeTurn { .. }
    | core::Held::Cancel { .. }
    | core::Held::StopRun { .. } = held
    {
        stop::unavailable(engine, b"workers");
    } else if let core::Held::SettledCall { .. } | core::Held::NotesWritten { .. } | core::Held::NotesDeleted { .. } =
        held
    {
        stop::unavailable(engine, b"accounts");
    } else if let core::Held::Applied { .. }
    | core::Held::ApplicationDelivery { .. }
    | core::Held::ApplicationWatchEnded { .. } = held
    {
        stop::invalid_restore(engine);
    } else {
        unreachable!("the root forwards only non-connector engine outputs: {held:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::{Token, host, message_record, relay_record};
    use jig_domain_tasks as tasks;
    use skein_lib::Wall;

    #[test]
    fn host_deliveries_render_the_original_link_records() {
        let (run, attempt) = (Token::new(2), Token::new(3));
        let message = tasks::Word {
            number: 7,
            from: tasks::Party::Person(8),
            kind: tasks::MessageKind::ProposalDecision { proposal: 9, accepted: true },
            words: b"Hello".as_slice().into(),
            at: Wall::from_nanos(1),
            hits: 1,
            eligible: true,
        };
        assert_eq!(
            message_record(2, 3, &message),
            host::LinkDown::Message {
                run,
                attempt,
                name: Token::new(7),
                sender: b"8".as_slice().into(),
                words: b"Proposal accepted 9:\nHello".as_slice().into(),
                finish_requested: false,
            }
        );
        for answer in [host::Relayed::Busy, host::Relayed::Answer { error: true, text: b"refused".as_slice().into() }] {
            let expected = match &answer {
                host::Relayed::Busy => host::Relayed::Busy,
                host::Relayed::Answer { error, text } => host::Relayed::Answer { error: *error, text: text.clone() },
            };
            assert_eq!(
                relay_record(2, 3, b"opaque call".as_slice().into(), answer),
                host::LinkDown::Relayed { run, attempt, call: b"opaque call".as_slice().into(), answer: expected }
            );
        }
    }
}
