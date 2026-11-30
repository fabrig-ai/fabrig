//! Routing `see` reads through the root (temper/docs/design/domain/agent/ask-temper.md, 1).
pub(super) mod forge;
pub(crate) mod person;
pub(super) mod proposal;

use super::host_route::FlightRender;
use super::{Decision, Delivery, Domain, Env, Limits, ReplyTo, Work, emit};
use alloc::boxed::Box;
use jig_domain_core as core;
use temper_engine_domain_see::SeeAnswer;
pub(crate) use temper_engine_domain_see::{Address, address};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Access {
    General,
    ProjectTasks,
}

/// A `see` read in flight (domain/agent/ask-temper.md, 1).
#[derive(Hash, Debug)]
pub(crate) struct SeeFlight {
    pub line: Box<[u8]>,
    pub reading: SeeReading,
}
#[derive(Hash, Debug)]
pub(crate) enum SeeReading {
    Settings,
    Head,
    File,
    Proposal,
    Person(Box<person::Flight>),
}

pub(crate) fn call(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    key: crate::CallKey,
    line: Box<[u8]>,
    from: u32,
) {
    let right = to.into_token();
    let to = ReplyTo::new(right);
    let flight = domain.call_renders.get(&right).expect("admitted see flight");
    let project = flight.project.expect("caller project");
    let caller = flight.requester.expect("caller requester");
    let address = address(&line, project);
    if flight.see_access == Access::ProjectTasks && !temper_engine_domain_see::person::task_address(&address) {
        deliver(env, decision, to, line, from, SeeAnswer::Unknown);
        return;
    }
    let read = match address {
        Address::Ways => {
            let party = match caller {
                jig_domain_core_vocabulary::tasks::Party::Person(party) => party,
                jig_domain_core_vocabulary::tasks::Party::Task(_)
                | jig_domain_core_vocabulary::tasks::Party::Deployment { .. } => {
                    deliver(env, decision, to, line, from, SeeAnswer::Unknown);
                    return;
                }
            };
            let answer = match super::ways::read_document(domain, env, decision, project, party) {
                Some(document) => SeeAnswer::Ways(Box::new(document)),
                None => SeeAnswer::Unknown,
            };
            deliver(env, decision, to, line, from, answer);
            return;
        }
        Address::Inventory => core::SettingsRead::Inventory,
        Address::Setting(setting) => core::SettingsRead::Setting { setting, revision: 0 },
        Address::Revisions => core::SettingsRead::Revisions { before: None },
        Address::Revision { number } => core::SettingsRead::Revision { number },
        Address::Landing => {
            forge::landing(domain, env, decision, to, project, line, from);
            return;
        }
        Address::Gates { repository } => {
            forge::gates(domain, env, decision, to, project, line, from, repository);
            return;
        }
        Address::File { repository, path, branch } => {
            forge::file(domain, env, decision, to, key, line, from, repository, path, branch);
            return;
        }
        Address::Proposal { proposer, number } => {
            proposal::read(domain, env, decision, to, key, line, from, proposer, number);
            return;
        }
        Address::Page { name } => {
            deliver(env, decision, to, line, from, SeeAnswer::Page { name });
            return;
        }
        Address::Search { words } => {
            deliver(env, decision, to, line, from, SeeAnswer::Search { words });
            return;
        }
        address @ (Address::Me
        | Address::Project
        | Address::Goals { .. }
        | Address::Tasks
        | Address::Task { .. }
        | Address::Tree { .. }
        | Address::Activity { .. }
        | Address::Turn { .. }
        | Address::Change { .. }
        | Address::Changes
        | Address::Inbox) => {
            person::read(domain, to, key, line, from, address);
            return;
        }
        Address::Unknown => {
            deliver(env, decision, to, line, from, SeeAnswer::Unknown);
            return;
        }
    };
    let requested = match &read {
        core::SettingsRead::Revision { number } => Some(u64::from(*number)),
        core::SettingsRead::Inventory | core::SettingsRead::Setting { .. } | core::SettingsRead::Revisions { .. } => {
            None
        }
    };
    let asked = match &read {
        core::SettingsRead::Setting { setting, revision } => Some((*setting, *revision)),
        core::SettingsRead::Inventory | core::SettingsRead::Revision { .. } | core::SettingsRead::Revisions { .. } => {
            None
        }
    };
    let right = to.into_token();
    domain.call_renders.get_mut(&right).expect("decoded see flight").render = FlightRender::Settings {
        see: Some(Box::new(SeeFlight { line, reading: SeeReading::Settings })),
        from,
        requested,
        asked,
    };
    domain.work.push(Work::Engine(core::Event::Hosting(core::engine::host::Hosting::Read {
        reader: core::reads::Reader::Run { to: ReplyTo::new(right), key, standing: core::reads::Standing::Itself },
        read: read.into_read(),
    })));
}

pub(super) fn deliver(
    env: &Env<Limits>,
    decision: &mut Decision,
    to: ReplyTo,
    line: Box<[u8]>,
    from: u32,
    answer: SeeAnswer,
) {
    emit(
        decision,
        &env.limits,
        Delivery::Host(Box::new(super::HostDelivery::See { to, line, from, answer: Box::new(answer) })),
    );
}
