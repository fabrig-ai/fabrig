//! Exhaustive routing of the root's journal, with values kept in their owners (service.md, 4).
use crate::{Engine, PartyOutput, clients, stop};
use alloc::boxed::Box;
use jig_domain_contract as jig;
use jig_domain_core as core;
use jig_domain_core::engine::application::Out as ApplicationOut;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::engine::party;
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
                    &mut engine.tools,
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
        root::Request::Party(value) => party_now(engine, value),
        root::Request::Assemble(value) => assemble(engine, value),
        root::Request::ApplicationNow(out) => match out {
            ApplicationOut::Indexed { .. } | ApplicationOut::Recalled { .. } | ApplicationOut::NotesRefused { .. } => {
                stop::unavailable(engine, b"accounts");
            }
            // The root keeps the start state; the service handles a refusal on Stop.
            ApplicationOut::Start { .. }
            | ApplicationOut::Refused { .. }
            | ApplicationOut::RecipesMoved { .. }
            | ApplicationOut::ChartersRefused { .. } => {}
            ApplicationOut::ProjectMade { .. }
            | ApplicationOut::Drained
            | ApplicationOut::CharterNotesErased { .. }
            | ApplicationOut::Restarting { .. }
            | ApplicationOut::Acted { .. }
            | ApplicationOut::Read { .. }
            | ApplicationOut::Numbered { .. }
            | ApplicationOut::RequestRefused { .. }
            | ApplicationOut::BriefFailed { .. }
            | ApplicationOut::RestoreRefused
            | ApplicationOut::Workers(_)
            | ApplicationOut::Providers(_)
            | ApplicationOut::SettingsRestored { .. }
            | ApplicationOut::SettingsBrought(_)
            | ApplicationOut::RunSettingsRefused { .. }
            | ApplicationOut::SettingsHead { .. }
            | ApplicationOut::CaughtUp { .. }
            | ApplicationOut::FundingPolicy { .. }
            | ApplicationOut::SoleOwner { .. }
            | ApplicationOut::FundingPeriod { .. }
            | ApplicationOut::Status { .. }
            | ApplicationOut::Catalogue { .. }
            | ApplicationOut::Facts { .. }
            | ApplicationOut::TaskWatch(_) => {
                unreachable!("the test root routes these outputs itself")
            }
        },
        root::Request::Account(request) => {
            // Configuration is parsed whole; inactive account components receive no requests.
            if let Some(accounts) = &mut engine.accounts {
                accounts.request(request);
            }
        }
        root::Request::Busy { event } => {
            if let Some(drain) = &mut engine.drain {
                drain.busy.push(event);
            } else {
                engine.outputs.push(PartyOutput::Busy(event));
            }
        }
        root::Request::Staged(_) => unreachable!("the live protocol declares no fixture connector"),
        root::Request::Stop => stop::invalid_restore(engine),
    }
}

fn deliver(engine: &mut Engine, delivery: root::Delivery) {
    match delivery {
        root::Delivery::Resume(_) | root::Delivery::Connector(..) | root::Delivery::Hosting(_) => {
            unreachable!("the root resumes its own start continuation")
        }
        root::Delivery::ProjectMade { .. } => {}
        root::Delivery::EngineApplication(out) => application_held(engine, out),

        root::Delivery::System { connector: number, call } => {
            let event = system(engine, number).answer(call);
            queue_system_answer(engine, number, event, None);
        }
        root::Delivery::LostRead { connector, resource, call, .. } => {
            let event = system(engine, connector).answer(call);
            queue_system_answer(engine, connector, event, Some(resource));
        }
        root::Delivery::Projection { connector, feed } => {
            if feed.closing {
                engine.events.push(root::Event::connector_up(
                    connector,
                    jig::Up::Projections(jig::projections::Up::Settled { goal: feed.goal.number }),
                ));
            }
        }
        root::Delivery::Procedure { connector: number, code, context, .. } => {
            if number == 1
                && let Some(prefix) = &engine.first_procedure
            {
                engine.events.push(root::Event::Connector {
                    number,
                    event: root::procedure_input(&context, code, prefix.clone()),
                });
            } else {
                stop::unavailable(engine, b"procedures");
            }
        }
        root::Delivery::Party(value) => party_held(engine, value),
        root::Delivery::Assemble(value) => assemble(engine, value),
        root::Delivery::Host { channel, down } => host_notice(engine, channel, down),
        root::Delivery::Store(out) => crate::store::request(engine, jig_test_store::StoreOut::Engine(out)),
        root::Delivery::ConnectorLoad { number, after } => {
            crate::store::request(engine, jig_test_store::StoreOut::ConnectorLoad { number, after });
        }
        held @ (root::Delivery::ApplicationDocument { .. }
        | root::Delivery::ApplicationRead { .. }
        | root::Delivery::Application { .. }) => connector_application(engine, held),
        root::Delivery::Link { channel, down } => {
            if let jig_domain_host::LinkDown::Relayed { run, attempt, call, .. } = &down {
                engine.tools.forget_name(channel, *run, *attempt, call);
            }
            if let Some(workers) = &mut engine.workers {
                workers.send(engine.env.now, channel, down, &engine.values, &mut engine.tools, &mut engine.events);
            }
        }
        root::Delivery::AssignedJob { channel, job, items } => assigned_job(engine, channel, job, items),
        root::Delivery::Assigned { channel, assignment } => {
            if let Some(workers) = &mut engine.workers {
                workers.assignment(
                    engine.env.now,
                    channel,
                    assignment,
                    &engine.values,
                    &mut engine.tools,
                    &mut engine.events,
                );
            }
        }
        root::Delivery::CallBusy { channel, task, attempt, name } => {
            engine.tools.forget_name(channel, Token::new(task), Token::new(attempt), &name);
            send_host(engine, channel, relay_record(task, attempt, name, host::Relayed::Busy));
        }
        root::Delivery::Message { channel, task, attempt, word } => {
            let down = jig_protocol_charter::message(Token::new(task), Token::new(attempt), &word);
            send_host(engine, channel, down);
        }
        root::Delivery::CallAnswer { channel, task, attempt, name, call, .. } => match call.answer {
            core::SettledAnswer::Host { error, body } => {
                engine.tools.forget_name(channel, Token::new(task), Token::new(attempt), &name);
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

fn queue_system_answer(
    engine: &mut Engine,
    number: u16,
    event: connector::SystemEvent,
    writer: Option<jig::resources::Name>,
) {
    let drift = if let connector::SystemEvent::Fact { resource, origin: connector::Origin::Other, .. } = &event {
        Some(connector::SystemEvent::Drift { resource: resource.clone() })
    } else {
        None
    };
    let settlement = match writer {
        Some(resource) => root::Event::WriterRead { connector: number, resource, event },
        None => root::Event::Connector { number, event: connector::Event::System(event) },
    };
    engine.events.push(settlement);
    if let Some(event) = drift {
        engine.events.push(root::Event::Connector { number, event: connector::Event::System(event) });
    }
}

fn connector_application(engine: &mut Engine, held: root::Delivery) {
    if let Some(clients) = &mut engine.clients {
        clients.down(clients::application(held).expect("application output"));
    } else {
        engine.outputs.push(PartyOutput::Held(held));
    }
}

fn assigned_job(engine: &mut Engine, channel: Token, job: host::JobAssignment, items: Option<Box<[u8]>>) {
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
            &mut engine.tools,
            &mut engine.events,
        );
    }
}

fn send_host(engine: &mut Engine, channel: Token, down: host::LinkDown) {
    if let Some(workers) = &mut engine.workers {
        workers.send(engine.env.now, channel, down, &engine.values, &mut engine.tools, &mut engine.events);
    }
}

fn relay_record(task: u64, attempt: u64, call: Box<[u8]>, answer: host::Relayed) -> host::LinkDown {
    host::LinkDown::Relayed { run: Token::new(task), attempt: Token::new(attempt), call, answer }
}

pub(super) fn system(engine: &mut Engine, number: u16) -> &mut crate::system::System {
    let index = usize::from(number.checked_sub(1).expect("connector numbers start at one"));
    engine.systems.get_mut(index).expect("the test application owns two connectors")
}

fn application_held(engine: &mut Engine, out: ApplicationOut) {
    match out {
        ApplicationOut::Drained => stop::drained(engine),
        ApplicationOut::FundingPolicy { .. } | ApplicationOut::SoleOwner { .. } | ApplicationOut::Restarting { .. } => {
        }
        answer @ (ApplicationOut::Acted { .. }
        | ApplicationOut::Read { .. }
        | ApplicationOut::CharterNotesErased { .. }) => {
            engine.outputs.push(PartyOutput::Held(root::Delivery::EngineApplication(answer)));
        }
        ApplicationOut::ProjectMade { .. }
        | ApplicationOut::Facts { .. }
        | ApplicationOut::TaskWatch(_)
        | ApplicationOut::Numbered { .. }
        | ApplicationOut::Start { .. }
        | ApplicationOut::Refused { .. }
        | ApplicationOut::RequestRefused { .. }
        | ApplicationOut::BriefFailed { .. }
        | ApplicationOut::RestoreRefused
        | ApplicationOut::Workers(_)
        | ApplicationOut::Providers(_)
        | ApplicationOut::SettingsRestored { .. }
        | ApplicationOut::SettingsBrought(_)
        | ApplicationOut::RunSettingsRefused { .. }
        | ApplicationOut::SettingsHead { .. }
        | ApplicationOut::CaughtUp { .. }
        | ApplicationOut::FundingPeriod { .. }
        | ApplicationOut::Status { .. }
        | ApplicationOut::Catalogue { .. }
        | ApplicationOut::Indexed { .. }
        | ApplicationOut::Recalled { .. }
        | ApplicationOut::NotesRefused { .. }
        | ApplicationOut::RecipesMoved { .. }
        | ApplicationOut::ChartersRefused { .. } => {
            unreachable!("the test root routes these outputs itself")
        }
    }
}

fn assemble(engine: &mut Engine, value: Assemble) {
    match value {
        Assemble::Answer { to, key, part, .. } => {
            if let Some(event) = engine.tools.render(to, key, &part, true) {
                engine.events.push(event);
            }
        }
        value @ Assemble::Read { kind: core::reads::RunReadKind::Requester, .. } => {
            engine.outputs.push(PartyOutput::Assemble(value));
        }
        Assemble::Read { to, key, kind, answer, .. } => match kind {
            core::reads::RunReadKind::Settings => {
                let answer = core::SettingsAnswer::from_read(*answer).expect("settings answer");
                if let Some(event) = engine.tools.settings_answer(to, key, &answer) {
                    engine.events.push(event);
                }
            }
            core::reads::RunReadKind::Proposal => {
                let answer = core::ProposalRead::from_read(*answer).expect("settings proposal answer");
                if let Some(event) = engine.tools.proposal_read(to, key, &answer) {
                    engine.events.push(event);
                }
            }
            core::reads::RunReadKind::RelatedTaskText | core::reads::RunReadKind::Models => engine.tools.forget(key),
            core::reads::RunReadKind::Requester => unreachable!("requester read delivered to party output"),
        },
        Assemble::Effect { to, key, part } => {
            if let Some(event) = engine.tools.render(to, key, &part, false) {
                engine.events.push(event);
            }
        }
        Assemble::NoteBusy { key, .. } | Assemble::Refused { key, .. } => engine.tools.forget(key),
        Assemble::CallRoomRefused { .. } | Assemble::LoadedNote { .. } => {
            unreachable!("this root does not check loaded notes")
        }
        Assemble::CharterRoom { .. } => unreachable!("this root supplies no measured host-part costs"),
        Assemble::Claimed(_) | Assemble::Dropped { .. } => unreachable!("the root owns assignment assembly"),
        Assemble::ProofRestored { .. } | Assemble::ProofDropped { .. } => {
            unreachable!("proof notices stay at the root")
        }
    }
}

fn host_notice(engine: &mut Engine, channel: core::engine::host::Channel, down: core::engine::host::Down) {
    use core::engine::host::Down;
    use jig_protocol_engine_workers::Event as Worker;
    let channel = channel.0;
    let input = match down {
        Down::ModelGiven(given) => {
            if let Some(workers) = &mut engine.workers {
                let down = workers.model_given(*given);
                workers.send(engine.env.now, channel, down, &engine.values, &mut engine.tools, &mut engine.events);
            }
            return;
        }
        Down::OutputBusy { run, attempt, output } => Worker::OutputBusy { channel, run, attempt, output },
        Down::PartBusy { run, attempt, part } => Worker::PartBusy { channel, run, attempt, part },
        Down::TurnBusy { run, attempt, turn } => Worker::TurnBusy { channel, run, attempt, turn },
        Down::Refuse { .. } => Worker::NotAdmitted { channel, text: b"not admitted".as_slice().into() },
        Down::Link(..) | Down::Assign(_) | Down::AssignJob(_) | Down::Message { .. } | Down::Relayed { .. } => {
            unreachable!("only host notices below the link records")
        }
    };
    if let Some(workers) = &mut engine.workers {
        workers.down(engine.env.now, input, &mut engine.tools, &mut engine.events);
    }
}

fn party_now(engine: &mut Engine, value: party::Out) {
    if let Some(clients) = &mut engine.clients {
        let event = clients::immediate(value, &mut engine.admission).expect("immediate client output");
        clients.down(event);
    } else {
        engine.outputs.push(PartyOutput::Immediate(value));
    }
}

fn party_held(engine: &mut Engine, value: party::Out) {
    match value {
        value @ (party::Out::PublicRead { .. }
        | party::Out::Read { .. }
        | party::Out::Delivery { .. }
        | party::Out::WatchEnded { .. }
        | party::Out::Reply { .. }
        | party::Out::CarriedUnused { .. }) => {
            if let Some(client) = &mut engine.clients {
                client.down(clients::to_component(value).expect("clients output"));
            } else {
                engine.outputs.push(PartyOutput::Held(root::Delivery::Party(value)));
            }
        }
        party::Out::NeedArrived { .. } => {}
        value @ (party::Out::Result { .. } | party::Out::SourceSignedOut { .. }) => {
            engine.outputs.push(PartyOutput::Held(root::Delivery::Party(value)));
        }
        party::Out::Applied { .. }
        | party::Out::ApplicationDelivery { .. }
        | party::Out::ApplicationWatchEnded { .. } => {
            stop::invalid_restore(engine);
        }
        party::Out::SignInRefused { .. }
        | party::Out::WatchRefused { .. }
        | party::Out::RunText { .. }
        | party::Out::CharterRoom { .. } => {
            unreachable!("immediate party output must not be held");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Token, host, relay_record};
    use jig_domain_tasks as tasks;
    use skein_lib::Wall;

    #[test]
    fn host_deliveries_render_the_original_link_records() {
        let (run, attempt) = (Token::new(2), Token::new(3));
        let message = tasks::Word {
            number: 7,
            from: tasks::Party::Person(8),
            kind: tasks::MessageKind::ProposalDecision { proposal: 9, accepted: true },
            forced: false,
            words: b"Hello".as_slice().into(),
            at: Wall::from_nanos(1),
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        };
        assert_eq!(
            jig_protocol_charter::message(run, attempt, &message),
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
