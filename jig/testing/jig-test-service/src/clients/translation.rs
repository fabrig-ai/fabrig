//! Exhaustive clients' boundary translations (client/domain/client/README.md, 2, and client/domain/client/small-store.md, 1).
use jig_client_test_protocol_wire::codec;
use jig_domain_core as core;
use jig_domain_core::engine::party;
use jig_domain_people as people;
use jig_protocol_engine_clients as kit;
use jig_test_domain as root;
use skein_lib::Token;

pub(crate) fn to_component(held: party::Out) -> Option<kit::Event> {
    if let party::Out::Reply { to, reply } = held {
        return Some(kit::Event::Reply { to, reply });
    }
    if let party::Out::PublicRead { reply, answer } = held {
        return Some(kit::Event::Public { reply, answer });
    }
    if let party::Out::Read { reply, answer } = held {
        return Some(kit::Event::Read { reply, answer });
    }
    if let party::Out::Delivery { watcher, document } = held {
        return Some(kit::Event::Delivery { watcher, document });
    }
    if let party::Out::WatchEnded { watcher, why } = held {
        return Some(kit::Event::WatchEnded { watcher, why });
    }
    if let party::Out::CarriedUnused { number } = held {
        return Some(kit::Event::Application(kit::FromApplication::Unused { number }));
    }
    None
}

pub(crate) fn immediate(now: party::Out, admission: &mut Option<Token>) -> Option<kit::Event> {
    match now {
        party::Out::SignInRefused { to } => Some(kit::Event::SignInRefused { to }),
        party::Out::WatchRefused { watcher, why } => {
            if *admission == Some(watcher) {
                *admission = None;
            }
            Some(kit::Event::WatchRefused { watcher, why })
        }
        party::Out::RunText { watcher, turn, from, to, text, cut, call, writing, .. } => {
            Some(kit::Event::RunText { watcher, turn, from, to, text, cut, call, writing })
        }
        party::Out::Reply { .. }
        | party::Out::CharterRoom { .. }
        | party::Out::PublicRead { .. }
        | party::Out::Read { .. }
        | party::Out::Delivery { .. }
        | party::Out::WatchEnded { .. }
        | party::Out::CarriedUnused { .. }
        | party::Out::Result { .. }
        | party::Out::NeedArrived { .. }
        | party::Out::SourceSignedOut { .. }
        | party::Out::Applied { .. }
        | party::Out::ApplicationDelivery { .. }
        | party::Out::ApplicationWatchEnded { .. } => None,
    }
}

pub(crate) fn application(value: root::Delivery) -> Option<kit::Event> {
    let value = match value {
        root::Delivery::ApplicationDocument { watcher, number, document } => {
            kit::FromApplication::Delivery { watcher, family: number, record: codec::document(&document) }
        }
        root::Delivery::ApplicationRead { reply, number, answer } => {
            kit::FromApplication::Read { reply, family: number, record: Some(codec::read_answer(&answer)) }
        }
        root::Delivery::Application { to, number, outcome } => {
            kit::FromApplication::Answered { to, family: number, record: codec::outcome(&outcome) }
        }
        root::Delivery::Link { .. }
        | root::Delivery::ProjectMade { .. }
        | root::Delivery::EngineApplication(_)
        | root::Delivery::Host { .. }
        | root::Delivery::CallBusy { .. }
        | root::Delivery::Projection { .. }
        | root::Delivery::Message { .. }
        | root::Delivery::Party(..)
        | root::Delivery::CallAnswer { .. }
        | root::Delivery::AssignedJob { .. }
        | root::Delivery::Assigned { .. }
        | root::Delivery::Assemble(_)
        | root::Delivery::Hosting(..)
        | root::Delivery::System { .. }
        | root::Delivery::LostRead { .. }
        | root::Delivery::Store(_)
        | root::Delivery::Connector(..)
        | root::Delivery::Resume(_)
        | root::Delivery::ConnectorLoad { .. }
        | root::Delivery::Procedure { .. } => return None,
    };
    Some(kit::Event::Application(value))
}

pub(crate) fn watcher(value: &party::In) -> Option<Token> {
    if let party::In::Watch { watcher, .. } | party::In::WatchRun { watcher, .. } = value {
        return Some(*watcher);
    }
    None
}

pub(crate) fn starting(value: party::In) -> Option<kit::Event> {
    let value = if let party::In::Act {
        act,
        carrying: None | Some(core::Carrying::Settings(_) | core::Carrying::Proposed(_) | core::Carrying::Model(_)),
        ..
    } = value
    {
        if let jig_domain_contract::ops::Actor::Party { reply, .. } = act.by {
            return Some(kit::Event::Reply { to: reply, reply: people::Reply::Again(people::Again::NotReady) });
        }
        return None;
    } else {
        value
    };
    if let party::In::SignIn { reply_to, .. }
    | party::In::Renew { reply_to, .. }
    | party::In::SignOut { reply_to, .. } = value
    {
        return Some(kit::Event::Reply { to: reply_to, reply: people::Reply::Again(people::Again::NotReady) });
    }
    if let party::In::PublicRead { reply, .. } = value {
        return Some(kit::Event::Public { reply, answer: core::PublicAnswer::Busy });
    }
    if let party::In::Read { reader: core::reads::Reader::Party { reply, .. }, .. } = value {
        return Some(kit::Event::Read { reply, answer: core::reads::Answer::None(core::reads::Why::Busy) });
    }
    if let party::In::Watch { watcher, .. } | party::In::WatchRun { watcher, .. } = value {
        return Some(kit::Event::WatchRefused { watcher, why: core::WatchRefusal::Busy });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::ReplyTo;

    #[test]
    fn renewal_while_starting_is_answered_not_ready() {
        const SIGN_IN: u64 = 10;
        const DESTINATION: Token = Token::new(33);
        let Some(kit::Event::Reply { to, reply }) =
            starting(party::In::Renew { reply_to: ReplyTo::new(DESTINATION), sign_in: SIGN_IN })
        else {
            panic!("starting must answer a renewal");
        };
        assert_eq!(to, ReplyTo::new(DESTINATION));
        assert_eq!(reply, people::Reply::Again(people::Again::NotReady));
    }
}
