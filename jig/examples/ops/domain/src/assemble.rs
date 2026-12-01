//! Take an output's application parts in the decision that owns them.
//! Peers with no application parts leave unread (jig/docs/design/domain/root.md, 7).
use crate::{ClientDocument, Domain, Event, Output};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{
    Peer, application,
    host::{Assemble, Assembled, Hosting, Job},
    party,
};
use jig_ops_domain_connectors::{Connector, connector, number};
use skein_lib::Token;

pub(crate) struct Assembly {
    pub(crate) output: Option<Output>,
    /// A watch ending also forgets the connector's part in this decision.
    pub(crate) forget: Option<(u16, Token)>,
}

impl Assembly {
    const CONSUMED: Self = Self { output: None, forget: None };

    fn deliver(output: Output) -> Self {
        Self { output: Some(output), forget: None }
    }
}

pub(crate) fn assemble(domain: &mut Domain, peer: Peer) -> Assembly {
    match peer {
        Peer::Hosting(Assemble::Claimed(claimed)) => Assembly::deliver(Output::ToChild(Box::new(Event::Jig(
            core::Event::Hosting(Hosting::Assembled(claimed_run(*claimed))),
        )))),
        Peer::Party(party::Out::ApplicationDelivery { watcher, connector: owner, subject }) => {
            let document = match connector(owner) {
                Some(Connector::Infrastructure) => ClientDocument::Infrastructure(Box::new(
                    domain.infrastructure.take_document(subject).expect("ready document belongs to its connector"),
                )),
                Some(Connector::Observability) => ClientDocument::Observability(Box::new(
                    domain.observability.take_document(subject).expect("ready document belongs to its connector"),
                )),
                None => unreachable!("configured connector"),
            };
            Assembly::deliver(Output::ApplicationDocument { watcher, document })
        }
        Peer::Party(party::Out::ApplicationWatchEnded { watcher, connector: owner, subject, why }) => Assembly {
            output: Some(Output::Jig(Peer::Party(party::Out::WatchEnded { watcher, why }))),
            forget: Some((owner, subject)),
        },
        Peer::Party(party::Out::Applied { to, connector: owner, token }) => {
            assert!(owner == number(Connector::Infrastructure), "application request owner");
            let outcome = domain
                .infrastructure
                .application_outcome(token)
                .expect("kept people token has its retained connector outcome");
            Assembly::deliver(Output::Application { to, outcome })
        }
        // The engine reports restart numbering and its gate through this port.
        Peer::Application(application::Out::Numbered { commits }) => {
            domain.restored_commits = Some(commits);
            Assembly::CONSUMED
        }
        Peer::Application(application::Out::Start { phase }) => {
            domain.start = crate::domain::StartState::Reported(phase);
            #[cfg(test)]
            if let Some(phase) = phase {
                domain.start_phases.push(phase).expect("the start's finite phase list");
            }
            Assembly::deliver(Output::Jig(Peer::Application(application::Out::Start { phase })))
        }
        Peer::Application(application::Out::Refused { phase, failure }) => {
            domain.start_failure = Some((phase, failure));
            domain.journal.stop();
            Assembly::CONSUMED
        }
        peer @ (Peer::Party(_)
        | Peer::Hosting(_)
        | Peer::Application(_)
        | Peer::Store(_)
        | Peer::Connector(..)
        | Peer::Host(..)
        | Peer::Resume(_)
        | Peer::Account(_)) => Assembly::deliver(Output::Jig(peer)),
    }
}

fn claimed_run(claimed: core::Claimed) -> Assembled {
    let core::Claimed { task, attempt, workspace, run, .. } = claimed;
    assert!(workspace.is_empty(), "ops has no workspace planner");
    match run {
        core::ClaimedRun::Agent { assignment, kinds, version, .. } => {
            Assembled::Run { assignment, kinds, version, workstream: task }
        }
        core::ClaimedRun::Job { kind, spec, deadline, result, grants } => Assembled::Job(Box::new(Job {
            task,
            attempt,
            workstream: task,
            kind,
            spec,
            deadline,
            result,
            grants,
            workspace: None,
        })),
    }
}
