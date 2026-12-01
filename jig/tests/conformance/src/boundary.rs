//! Translate the test root's released outputs to the kit's ports or its own fakes.
use crate::{Delivery, Testing, actions::World, core, root};
use core::engine::{Peer, application, host};
use jig_conformance::Played;
use skein_lib::Token;

pub(super) fn peer(output: Delivery) -> Played<Testing> {
    let held = match output {
        Delivery::Peer(peer) => return Played::Peer(peer),
        own @ (Delivery::Busy(_) | Delivery::Staged(_)) => return Played::Own(own),
        Delivery::Held(held) => held,
    };
    Played::Peer(match held {
        root::Delivery::Store(out) => Peer::Store(out),
        root::Delivery::Link { channel, down } => Peer::Host(host::Channel(channel), host::Down::Link(down, None)),
        root::Delivery::Host { channel, down } => Peer::Host(channel, down),
        root::Delivery::Assigned { channel, assignment } => {
            Peer::Host(host::Channel(channel), host::Down::Assign(Box::new(assignment)))
        }
        root::Delivery::Message { channel, task, attempt, word } => Peer::Host(
            host::Channel(channel),
            host::Down::Message { run: Token::new(task), attempt: Token::new(attempt), word },
        ),
        root::Delivery::CallBusy { channel, task, attempt, name } => Peer::Host(
            host::Channel(channel),
            host::Down::Relayed {
                run: Token::new(task),
                attempt: Token::new(attempt),
                call: name,
                answer: None,
                source: host::RelaySource::Unowned,
            },
        ),
        root::Delivery::CallAnswer { channel, task, attempt, name, call, .. } => Peer::Host(
            host::Channel(channel),
            host::Down::Relayed {
                run: Token::new(task),
                attempt: Token::new(attempt),
                call: name,
                answer: Some(call),
                source: host::RelaySource::Owned { revision: None },
            },
        ),
        root::Delivery::Party(out) => Peer::Party(out),
        root::Delivery::EngineApplication(out) => Peer::Application(out),
        root::Delivery::ProjectMade { project, period } => {
            Peer::Application(application::Out::ProjectMade { project, period })
        }
        root::Delivery::Assemble(out) => Peer::Hosting(out),
        root::Delivery::Resume(resume) => Peer::Resume(resume),
        root::Delivery::Hosting(input) => {
            return Played::Back(root::Event::Engine(core::Event::Hosting(host::Hosting::Assembled(input))));
        }
        root::Delivery::Connector(number, released) => {
            return Played::Back(root::Event::Connector {
                number: number.0,
                event: crate::connector::Event::Released(released),
            });
        }
        own @ (root::Delivery::ConnectorLoad { .. }
        | root::Delivery::AssignedJob { .. }
        | root::Delivery::ApplicationDocument { .. }
        | root::Delivery::ApplicationRead { .. }
        | root::Delivery::Application { .. }
        | root::Delivery::Projection { .. }
        | root::Delivery::System { .. }
        | root::Delivery::LostRead { .. }
        | root::Delivery::Procedure { .. }) => return Played::Own(Delivery::Held(own)),
    })
}

/// A story's typed engine inputs go through the kit; its own connector
/// observations are made on the systems side on the way into the root.
pub trait SendStory {
    fn send_story(&mut self, event: root::Event);
}

impl SendStory for World {
    fn send_story(&mut self, event: root::Event) {
        match root::port_input(event) {
            Ok(input) => self.give(input),
            Err(event) => {
                let clock = self.clock();
                let event = self.systems.inbound(&self.store, clock, event).expect("observe fixture input");
                self.send(event);
            }
        }
    }
}
