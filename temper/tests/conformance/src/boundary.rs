//! Temper's released values translated to jig's ports.
use crate::{Delivery as Output, Event, Temper};
use jig_conformance::Played;
use jig_domain_core::{
    self as core,
    engine::{Event as Port, Peer, application, host, party, store},
};
use skein_lib::Token;
use temper_engine_domain::{self as root, Delivery, HostDelivery, PartyRequest, StoreRequest, WorkerRequest};

pub(crate) fn peer(output: root::Request) -> Played<Temper> {
    match output {
        root::Request::ToChild(released) => Played::Back(Event::Root(root::Event::Released(released))),
        root::Request::Store(StoreRequest::Switch) => Played::Peer(Peer::Store(store::Out::Switch)),
        root::Request::Store(StoreRequest::Engine(request)) => Played::Peer(Peer::Store(request)),
        root::Request::Account(request) => Played::Peer(Peer::Account(request)),
        root::Request::Start { phase } => Played::Peer(Peer::Application(application::Out::Start { phase })),
        root::Request::StartRefused { phase, failure } => {
            Played::Peer(Peer::Application(application::Out::Refused { phase, failure }))
        }
        root::Request::Drained => Played::Peer(Peer::Application(application::Out::Drained)),
        root::Request::Party(request) => party_output(request),
        root::Request::Worker(WorkerRequest::Deliver(delivery)) => host_output(delivery),
        own => Played::Own(Output::Root(Box::new(own))),
    }
}

fn party_output(request: PartyRequest) -> Played<Temper> {
    let out = match request {
        PartyRequest::Deliver(Delivery::WebReply { to, reply }) => party::Out::Reply { to, reply },
        PartyRequest::Deliver(Delivery::Read { reply, answer }) => party::Out::Read { reply, answer },
        PartyRequest::Deliver(Delivery::Document { watcher, document }) => party::Out::Delivery { watcher, document },
        PartyRequest::Deliver(Delivery::WatchEnded { watcher, why }) => party::Out::WatchEnded { watcher, why },
        PartyRequest::Deliver(Delivery::Public { reply, answer }) => party::Out::PublicRead { reply, answer: *answer },
        PartyRequest::Deliver(Delivery::CarriedUnused { number }) => party::Out::CarriedUnused { number },
        PartyRequest::Deliver(Delivery::SourceSignedOut { to, channel, name, result }) => {
            party::Out::SourceSignedOut { to, channel, name, result }
        }
        PartyRequest::Deliver(Delivery::Result { task, person, words }) => party::Out::Result { task, person, words },
        PartyRequest::SignInRefused { to } => party::Out::SignInRefused { to },
        PartyRequest::WatchRefused { watcher, why } => party::Out::WatchRefused { watcher, why },
        PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing } => {
            // The conformance peer observes release, not the live revision, which is internal to jig.
            party::Out::RunText {
                watcher,
                turn,
                revision: 0,
                from,
                to,
                text,
                cut,
                call: call.map(|call| *call),
                writing,
            }
        }
        own => return Played::Own(Output::Root(Box::new(root::Request::Party(own)))),
    };
    Played::Peer(Peer::Party(out))
}

fn host_output(delivery: Delivery) -> Played<Temper> {
    let (channel, out) = match delivery {
        Delivery::Assigned { channel, assignment } => {
            (channel, host::Down::Assign(Box::new(assignment_port(*assignment))))
        }
        Delivery::Link {
            channel,
            down: jig_domain_link::LinkDown::Relayed { run, attempt, call, answer: jig_domain_link::Relayed::Busy },
        } => (channel, host::Down::Relayed { run, attempt, call, answer: None, source: host::RelaySource::Unowned }),
        // Temper's root has already consumed the worker admission.
        Delivery::ModelGiven { channel, given } => (channel, host::Down::ModelGiven(given)),
        Delivery::Link { channel, down } => (channel, host::Down::Link(down, None)),
        Delivery::OutputBusy { channel, task, attempt, output } => {
            (channel, host::Down::OutputBusy { run: Token::new(task), attempt: Token::new(attempt), output })
        }
        Delivery::PartBusy { channel, task, attempt, part } => {
            (channel, host::Down::PartBusy { run: Token::new(task), attempt: Token::new(attempt), part })
        }
        Delivery::TurnBusy { channel, task, attempt, turn } => {
            (channel, host::Down::TurnBusy { run: Token::new(task), attempt: Token::new(attempt), turn })
        }
        Delivery::Refuse { channel, hello } => (channel, host::Down::Refuse { hello }),
        Delivery::Host(host) => match *host {
            HostDelivery::Message { channel, run, attempt, word } => {
                (channel, host::Down::Message { run, attempt, word })
            }
            HostDelivery::Answer { channel, task, attempt, name, call } => (
                channel,
                host::Down::Relayed {
                    run: Token::new(task),
                    attempt: Token::new(attempt),
                    call: name,
                    answer: Some(call),
                    source: host::RelaySource::Owned { revision: None },
                },
            ),
            own => return host_own(Delivery::Host(Box::new(own))),
        },
        own => return host_own(own),
    };
    Played::Peer(Peer::Host(host::Channel(channel), out))
}

fn host_own(delivery: Delivery) -> Played<Temper> {
    Played::Own(Output::Root(Box::new(root::Request::Worker(WorkerRequest::Deliver(delivery)))))
}

fn assignment_port(assignment: root::Assignment) -> core::Assignment {
    let brief = assignment
        .sections
        .into_iter()
        .filter_map(|section| {
            let root::BriefKind::Core(kind) = section.kind else {
                return None;
            };
            Some(match section.body {
                root::BriefBody::Text(text) => jig_domain_brief::GatherPlaced::Core { kind, text },
                root::BriefBody::Missing(why) => jig_domain_brief::GatherPlaced::CoreMissing { kind, why },
            })
        })
        .collect();
    core::Assignment {
        brief,
        task: assignment.task,
        attempt: assignment.attempt,
        conversation: assignment.conversation,
        live: core::LiveAsk {
            text: assignment.live.text,
            input: assignment.live.input,
            reasoning: assignment.live.reasoning,
        },
        charter: assignment.charter,
        run: assignment.run,
        messages: assignment.messages,
        transcript: assignment.transcript,
        parts: assignment.parts,
        answered: assignment.settled,
        grants: assignment.grants,
    }
}

pub(crate) fn event(input: Port) -> root::Event {
    match input {
        Port::Store(store::In::Opened { pending }) => root::Event::Restart { pending },
        Port::Store(store::In::Switched) => root::Event::Store(root::StoreInput::Switched),
        Port::Store(input) => root::Event::Store(root::StoreInput::Engine(input)),
        Port::Host(host::Channel(channel), input) => {
            root::Event::Worker(root::WorkerInput::Link { channel, link: root::Link::Decoded(input) })
        }
        Port::Party(input) => root::Event::Party(party_input(input)),
        Port::Account(input) => root::Event::Account(input),
        Port::Application(application::In::Period { project, period, budget, next }) => {
            root::Event::Party(root::PartyInput::Period { project, period, budget, next })
        }
        Port::Application(input) => panic!("no temper root event for application input {input:?}"),
        Port::Hosting(_) => panic!("Hosting enters as the protocol stand's root event"),
        Port::Connector(..) => panic!("Connector enters as a root continuation"),
        Port::Resume(_) => panic!("Resume enters as a root continuation"),
    }
}

fn party_input(input: party::In) -> root::PartyInput {
    match input {
        party::In::SignIn { reply_to, identity, held, until } => {
            root::PartyInput::SignedIn { reply_to, identity, held, until }
        }
        party::In::Whose { reply_to, sign_in } => root::PartyInput::Whose { reply_to, sign_in },
        party::In::Renew { reply_to, sign_in } => root::PartyInput::Renew { reply_to, sign_in },
        party::In::SignOut { reply_to, sign_in } => root::PartyInput::SignOut { reply_to, sign_in },
        party::In::Act { act, carrying, models } => {
            root::PartyInput::Act { act, carrying, models, kinds: Box::new([]) }
        }
        party::In::Read { reader: core::reads::Reader::Party { reply, sign_in }, read } => {
            root::PartyInput::Read { reply_to: reply, sign_in, read: Box::new(read) }
        }
        party::In::Read {
            reader: core::reads::Reader::Run { .. } | core::reads::Reader::Application { .. }, ..
        }
        | party::In::ReadFacts { .. }
        | party::In::WatchTaskForApplication { .. }
        | party::In::UnwatchTaskForApplication { .. } => {
            panic!("run and application reads and watches do not enter at Temper's party boundary")
        }
        party::In::Watch { watcher, sign_in, subject, window } => {
            root::PartyInput::Watch { watcher, sign_in, subject, window }
        }
        party::In::WatchRun { watcher, sign_in, task, turn, offset } => {
            root::PartyInput::WatchRun { watcher, sign_in, task, turn, offset }
        }
        party::In::Unwatch { watcher } => root::PartyInput::Unwatch { watcher },
        party::In::Delivered { watcher } => root::PartyInput::Delivered { watcher },
        party::In::StreamDelivered { watcher } => root::PartyInput::StreamDelivered { watcher },
        party::In::PublicRead { reply, read } => root::PartyInput::PublicRead { reply, read },
    }
}

/// The forge stories read the released workspace and the fence of a named
/// Temper call. The kit takes the following host output at its ordinary port.
pub(crate) fn application_evidence(
    request: &root::Request,
    outputs: &mut Vec<jig_conformance::Output<root::Write, Output>>,
) {
    if let root::Request::Worker(WorkerRequest::Deliver(delivery)) = request {
        match delivery {
            Delivery::Assigned { assignment, .. } => {
                outputs.push(jig_conformance::Output::Deliver(Output::Workspace(assignment.clone())));
            }
            Delivery::Host(host) => {
                if let HostDelivery::Answer { name, call, .. } = host.as_ref()
                    && let Ok(name) = <[u8; 8]>::try_from(name.as_ref())
                    && let core::SettledAnswer::Host { error: false, body } = &call.answer
                    && let Ok(answer) = <[u8; 8]>::try_from(body.as_ref())
                {
                    outputs.push(jig_conformance::Output::Deliver(Output::StoryCall {
                        name: u64::from_be_bytes(name),
                        answer,
                    }));
                }
            }
            _ => {}
        }
    }
}
