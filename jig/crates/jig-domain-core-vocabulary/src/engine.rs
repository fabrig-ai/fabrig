//! The engine's in-process vocabulary
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2 and 2.6).

use alloc::boxed::Box;
use jig_domain_contract::{Ask, Connector, Released, Up};
use skein_lib::Token;

/// An input from the root, addressed to one of the ports.
#[derive(Hash, Debug)]
pub enum Event {
    Party(party::In),
    Application(application::In),
    Store(store::In),
    Connector(Connector, Up),
    Host(host::Channel, host::In),
    Hosting(host::Hosting),
    /// A continuation released by the journal.
    Resume(Resume),
    /// An accounts component's event or an application's credential grant.
    Account(jig_domain_accounts::Event),
}

/// How a root admits an engine input (jig/docs/design/domain/engine/vocabulary.md, 2.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// Finishes or advances admitted work, taken at any backlog.
    Taken,
    /// New work, handed back unchanged at the watermark.
    New,
    /// A public read, answered busy at the public watermark.
    Public,
}

/// The admission class of an engine input.
#[must_use]
pub fn class(input: &Event) -> Class {
    match input {
        Event::Party(input) => input.class(),
        Event::Application(input) => input.class(),
        Event::Account(event) => {
            if crate::vocabulary::account_new_work(event) {
                Class::New
            } else {
                Class::Taken
            }
        }
        Event::Host(_, input) => input.class(),
        Event::Store(_) | Event::Resume(_) => Class::Taken,
        Event::Hosting(input) => input.class(),
        Event::Connector(_, up) => connector_class(up),
    }
}

fn connector_class(up: &Up) -> Class {
    use jig_domain_contract::{
        effects, lifecycle, parts, procedures, projections, requests, resources, settings, topics,
    };
    match up {
        Up::Act { .. }
        | Up::Topics(
            topics::Up::News { .. }
            | topics::Up::Hold { .. }
            | topics::Up::Subscribe { .. }
            | topics::Up::Unsubscribe { .. }
            | topics::Up::Notice { .. },
        )
        | Up::Procedures(
            procedures::Up::Control { .. }
            | procedures::Up::Make { .. }
            | procedures::Up::MakeApplicationDelegate { .. }
            | procedures::Up::MakePersonQuestion(_)
            | procedures::Up::MakePersonApproval(_)
            | procedures::Up::MakePartyPerson(_),
        )
        | Up::Lifecycle(lifecycle::Up::Collaborators { .. }) => Class::New,
        Up::Resources(up) => match up {
            resources::Up::Resource { .. }
            | resources::Up::IdleBound { .. }
            | resources::Up::PoolSlots { .. }
            | resources::Up::Drift { .. }
            | resources::Up::Hold { .. } => Class::New,
            resources::Up::Holdings { .. }
            | resources::Up::DelegateHoldings { .. }
            | resources::Up::ProcedureHoldings { .. }
            | resources::Up::TaskContexts { .. }
            | resources::Up::ReadAfresh { .. }
            | resources::Up::Retained { .. }
            | resources::Up::Writer { .. }
            | resources::Up::WriterFreed { .. } => Class::Taken,
        },
        Up::Effects(up) => match up {
            effects::Up::Start { .. } => Class::New,
            effects::Up::ProjectRoster { .. }
            | effects::Up::EntryNumbers(_)
            | effects::Up::Owner { .. }
            | effects::Up::Described { .. }
            | effects::Up::Refused { .. }
            | effects::Up::Busy { .. }
            | effects::Up::Verdict { .. }
            | effects::Up::Outbox { .. }
            | effects::Up::Closed { .. }
            | effects::Up::Released { .. } => Class::Taken,
        },
        Up::Lifecycle(
            lifecycle::Up::Done { .. }
            | lifecycle::Up::Released { .. }
            | lifecycle::Up::Adopted { .. }
            | lifecycle::Up::Decided { .. }
            | lifecycle::Up::Adopt { .. },
        )
        | Up::Parts(
            parts::Up::Made { .. }
            | parts::Up::Lines { .. }
            | parts::Up::Freed
            | parts::Up::Public { .. }
            | parts::Up::Marked { .. }
            | parts::Up::Signers { .. }
            | parts::Up::Planned { .. }
            | parts::Up::Claim { .. }
            | parts::Up::Sized { .. }
            | parts::Up::Failed { .. },
        )
        | Up::Procedures(
            procedures::Up::Seed { .. }
            | procedures::Up::SeedPerson { .. }
            | procedures::Up::Step { .. }
            | procedures::Up::Waits { .. }
            | procedures::Up::Wake { .. }
            | procedures::Up::Repair(_),
        )
        | Up::Topics(
            topics::Up::NumberTopic { .. }
            | topics::Up::NumberCall { .. }
            | topics::Up::ReserveCall { .. }
            | topics::Up::Settle { .. }
            | topics::Up::Defer { .. },
        )
        | Up::Projections(projections::Up::Settled { .. } | projections::Up::Outbox { .. })
        | Up::Settings(
            settings::Up::Judged { .. }
            | settings::Up::Restored { .. }
            | settings::Up::Defaults { .. }
            | settings::Up::Unfit { .. },
        )
        | Up::Requests(
            requests::Up::Decided { .. }
            | requests::Up::Marked { .. }
            | requests::Up::KeyHeld { .. }
            | requests::Up::KeyFreed { .. }
            | requests::Up::Continue { .. }
            | requests::Up::Part { .. }
            | requests::Up::Reserve { .. },
        ) => Class::Taken,
    }
}

/// An output to the root, marked for its place in the decision.
#[derive(Hash, Debug)]
pub enum Request {
    /// A write for the decision's commit.
    Write(store::Write),
    Ask(Connector, Ask),
    /// The application judges the act in this step before it enters jig.
    AskApplication(Box<application::JudgeEntrance>),
    /// A `requests::Ask::Call` with `Disposition::Decided` and the core's retained typed part.
    AskDecided(Connector, jig_domain_contract::requests::Ask, Box<crate::CallPart>),
    Held(Peer),
    /// An output given once the decision is accepted, not held for its commit.
    Now(Peer),
}

/// Which timers the root admits at its watermark.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Admit {
    All,
    Finishing,
}

/// The peer addressed by an engine output.
#[derive(Hash, Debug)]
pub enum Peer {
    Party(party::Out),
    Store(store::Out),
    Connector(Connector, Released),
    Host(host::Channel, host::Down),
    Hosting(host::Assemble),
    /// The application itself.
    Application(application::Out),
    /// The engine itself, once the journal releases the continuation.
    Resume(Resume),
    /// A request to the accounts component, always under `Request::Now`.
    Account(jig_domain_accounts::Request),
}

/// The engine's in-process hosts' port.
pub mod host;

/// The engine's in-process store port.
pub mod store;

/// The engine's own continuation; the root does not read it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Resume(pub Token);

/// The application's in-process port.
pub mod application;

/// The engine's in-process parties' port.
pub mod party;

#[cfg(test)]
mod tests;
