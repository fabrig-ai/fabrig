//! Counted people for connector documents (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::Core;
use alloc::boxed::Box;
use jig_domain_contract::{parts::Signer, requests::ApplicationScope, settings::Roster};
use skein_lib::{List, length::usize_of};

pub(crate) fn replace(core: &mut Core, connector: u16, project: u32, persons: Box<[u64]>, holdings: u32) {
    if !core.open_project(project) || !core.config.connectors().contains(&connector) {
        return;
    }
    let key = (connector, project);
    let limit = usize_of(holdings);
    let persons = if persons.len() > limit {
        Box::from(persons.get(..limit).expect("bounded prefix of the notice"))
    } else {
        persons
    };
    if persons.is_empty() {
        if core.document_signers.remove(&key).is_none() {
            return;
        }
    } else {
        if core.document_signers.get(&key) == Some(&persons) {
            return;
        }
        let _previous = core.document_signers.insert(key, persons).expect("one set per known connector and project");
    }
    touch(core, Change::Set { connector, project });
}

pub(super) fn document(core: &Core, connector: u16, rosters: &[Roster]) -> Box<[Signer]> {
    let mut signers = List::uncapped();
    for roster in rosters {
        let project = roster.scope;
        let Some(persons) = core.document_signers.get(&(connector, project)) else { continue };
        for &person in persons {
            if let Some(identity) = core.people.identity(person) {
                signers
                    .push(Signer { project, person, login: identity.login.clone(), name: identity.name.clone() })
                    .expect("signers collected from bounded project sets");
            }
        }
    }
    signers.into_boxed()
}

pub(super) fn identity_changed(core: &mut Core, person: u64) {
    if !core.document_signers.is_empty() {
        touch(core, Change::Identity { person });
    }
}

pub(crate) fn roster_changed(core: &mut Core, project: u32) {
    if project != jig_domain_people::DEPLOYMENT {
        touch(core, Change::Roster { project });
    }
}

#[derive(Clone, Copy)]
enum Change {
    Set { connector: u16, project: u32 },
    Identity { person: u64 },
    Roster { project: u32 },
}

fn touch(core: &mut Core, change: Change) {
    if core.view_names.is_empty() {
        return;
    }
    for (id, _) in core.flights.iter() {
        let watcher = id.token();
        let Some((connector, _, scope, party, _)) = super::routes::application_subject(core, watcher) else {
            continue;
        };
        let touched = match change {
            Change::Set { connector: owner, project } => connector == owner && covers(core, scope, party, project),
            Change::Identity { person } => counted(core, connector, scope, party, person),
            Change::Roster { project } => covers(core, scope, party, project),
        };
        if touched {
            // Own-scope watchers can share a subject but have different rosters.
            let _new = core.changed_watches.insert(watcher).expect("bounded watch marks");
        }
    }
}

fn covers(core: &Core, scope: ApplicationScope, party: u64, project: u32) -> bool {
    match scope {
        ApplicationScope::Project(only) => only == project,
        ApplicationScope::Own => core.people.role(party, project).is_some(),
        ApplicationScope::Deployment => false,
    }
}

fn counted(core: &Core, connector: u16, scope: ApplicationScope, party: u64, person: u64) -> bool {
    for (&(_, project), persons) in core.document_signers.range((connector, 0)..=(connector, u32::MAX)) {
        if covers(core, scope, party, project) && persons.contains(&person) {
            return true;
        }
    }
    false
}
