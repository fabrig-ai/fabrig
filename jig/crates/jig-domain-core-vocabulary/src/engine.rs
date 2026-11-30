//! The engine's in-process vocabulary
//! (`jig/docs/design/domain/engine/vocabulary.md`, 2 and 2.6).

use crate::{Event, Request};
use jig_domain_contract::{Ask, Connector, Released, Up};
use skein_lib::Token;

/// An input from the root, addressed to the core or one of the ports.
#[derive(Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "the root moves a complete input by value")]
pub enum In {
    Core(Event),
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

impl In {
    /// Whether this input waits at the root's watermark as new work.
    #[must_use]
    pub fn new_work(&self) -> bool {
        use jig_domain_contract::{
            effects, lifecycle, parts, procedures, projections, requests, resources, settings, topics,
        };
        match self {
            Self::Core(event) => event.new_work(),
            Self::Application(event) => event.new_work(),
            Self::Account(event) => crate::vocabulary::account_new_work(event),
            Self::Host(_, host::In::Call(_) | host::In::Ask(_)) => true,
            Self::Host(_, host::In::Up(up)) => up.new_work(),
            Self::Host(_, host::In::Hello { .. } | host::In::Mismatch | host::In::Lost | host::In::Ended(_))
            | Self::Hosting(_)
            | Self::Store(_)
            | Self::Resume(_) => false,
            Self::Connector(_, up) => match up {
                Up::Act { .. }
                | Up::Topics(
                    topics::Up::News { .. }
                    | topics::Up::Subscribe { .. }
                    | topics::Up::Unsubscribe { .. }
                    | topics::Up::Notice { .. },
                )
                | Up::Procedures(procedures::Up::Control { .. } | procedures::Up::Make { .. })
                | Up::Lifecycle(lifecycle::Up::Collaborators { .. }) => true,
                Up::Resources(up) => match up {
                    resources::Up::Resource { .. }
                    | resources::Up::PoolSlots { .. }
                    | resources::Up::Drift { .. }
                    | resources::Up::Hold { .. } => true,
                    resources::Up::Holdings { .. }
                    | resources::Up::DelegateHoldings { .. }
                    | resources::Up::ProcedureHoldings { .. }
                    | resources::Up::ReadAfresh { .. }
                    | resources::Up::Retained { .. }
                    | resources::Up::Writer { .. }
                    | resources::Up::WriterFreed { .. } => false,
                },
                Up::Effects(up) => match up {
                    effects::Up::Start { .. } => true,
                    effects::Up::Described { .. }
                    | effects::Up::Refused { .. }
                    | effects::Up::Busy { .. }
                    | effects::Up::Verdict { .. }
                    | effects::Up::Outbox { .. }
                    | effects::Up::Closed { .. }
                    | effects::Up::Released { .. } => false,
                },
                Up::Lifecycle(
                    lifecycle::Up::Done { .. }
                    | lifecycle::Up::Released { .. }
                    | lifecycle::Up::Adopted { .. }
                    | lifecycle::Up::Decided { .. },
                )
                | Up::Parts(
                    parts::Up::Made { .. }
                    | parts::Up::Lines { .. }
                    | parts::Up::Public { .. }
                    | parts::Up::Marked { .. }
                    | parts::Up::Planned { .. }
                    | parts::Up::Claim { .. }
                    | parts::Up::Sized { .. }
                    | parts::Up::Failed { .. },
                )
                | Up::Procedures(
                    procedures::Up::Step { .. }
                    | procedures::Up::Waits { .. }
                    | procedures::Up::Wake { .. }
                    | procedures::Up::Repair(_),
                )
                | Up::Projections(projections::Up::Settled { .. } | projections::Up::Outbox { .. })
                | Up::Settings(
                    settings::Up::Judged { .. }
                    | settings::Up::Restored { .. }
                    | settings::Up::Defaults { .. }
                    | settings::Up::Unfit { .. },
                )
                | Up::Requests(
                    requests::Up::Decided { .. } | requests::Up::Marked { .. } | requests::Up::Part { .. },
                ) => false,
            },
        }
    }
}

/// An output to the root, marked for its place in the decision.
#[derive(Hash, Debug)]
pub enum Out {
    Core(Request),
    /// A write for the decision's commit.
    Write(store::Write),
    Ask(Connector, Ask),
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
    Store(store::Out),
    Connector(Connector, Released),
    Host(host::Channel, host::Down),
    /// The application itself.
    Application(application::Out),
    /// The engine itself, once the journal releases the continuation.
    Resume(Resume),
    /// A request to the accounts component, always under `Out::Now`.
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
