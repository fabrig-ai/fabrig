//! Configuration's first-start project seed and the deployment's roles
//! (protocol/configuration-engine.md, 1, and protocol/configuration.md, 7; domain/people/README.md, 3).

use crate::engine::Request;
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use skein_lib::{Env, List, Map, Queue};

use crate::{Core, Family, Limits, Output, Record, Write, fresh};

fn project_rows(core: &mut Core) -> Queue<(u32, authority::Policy)> {
    let projects = core::mem::replace(&mut core.seed_projects, Box::new([]));
    let mut rows = Queue::uncapped();
    for project in projects {
        rows.push((project.number, project.policy.policy));
        core.projects.push(project.number).expect("bounded seed projects");
        core.names.insert(project.number, project.name).expect("bounded seed names");
        core.permission_roles.insert(project.number, project.policy.permissions).expect("bounded seed permissions");
        core.template_overrides.insert(project.number, project.policy.templates).expect("bounded seed templates");
    }
    rows
}

pub(crate) fn start_seed(core: &mut Core, env: &Env<Limits>, out: &mut Queue<Output>) {
    let mut projects = project_rows(core);
    for _ in 0..projects.len() {
        let (project, policy) = projects.pop().expect("configured project");
        let mut facts = Queue::uncapped();
        crate::routing::step::step_authority(core, authority::Event::Restore { project, policy }, &mut facts);
        match facts.pop().expect("seed policy terminal") {
            authority::PolicyFact::Added { project: found } => assert!(found == project, "seed policy owner"),
            authority::PolicyFact::Refused { .. } => {
                let _refused = core.start_refuse(super::Failure::ProjectPolicy { project });
                return;
            }
            authority::PolicyFact::Changed { .. } | authority::PolicyFact::Dropped { .. } => {
                unreachable!("duplicate {:?}", crate::Key::People(people::Key::Policy(project)));
            }
        }
    }
    if !crate::settings::restart::first_start(core, env, out) {
        return;
    }
    let mut rows = people_rows(core, env);
    for _ in 0..rows.len() {
        let record = rows.pop().expect("configured seed row");
        if let people::Stored::Policy { .. } = &record {
            // The authority restore already owns this policy.
        } else {
            let mut child = Queue::uncapped();
            crate::routing::step::step_people(core, env, people::Event::Restore { record: record.clone() }, &mut child);
            assert!(child.is_empty(), "selected seed emits only explicit writes");
        }
        out.push(Output::Port(Request::Write(Write::Save(Record::People(record)))));
    }
}

fn people_rows(core: &mut Core, env: &Env<Limits>) -> Queue<people::Stored> {
    let owners = core::mem::replace(&mut core.seed_owners, Box::new([]));
    let mut identities = Map::with_capacity(env.limits.people.initial_owners);
    let mut rows = Queue::uncapped();
    let mut holdings = List::with_capacity(env.limits.people.holdings);
    for owner in &owners {
        if identities.get(&owner.identity).is_some() {
            continue;
        }
        let person = fresh(&mut core.counters, Family::Person).expect("first-start person space");
        let record = people::Stored::Person {
            number: person,
            identity: people::Identity { key: owner.identity.clone(), login: Box::new([]), name: Box::new([]) },
        };
        identities.insert(owner.identity.clone(), person).expect("bounded configured identities");
        rows.push(record);
        holdings.push(people::Holding { person, role: people::Role::Owner }).expect("configured owner roster");
    }
    rows.push(people::Stored::Roles { project: people::DEPLOYMENT, holdings: holdings.into_boxed() });
    for &project in &core.projects {
        core.counters.deployment.projects = core.counters.deployment.projects.max(u64::from(project));
        let policy = core.authority.policy(project).expect("configured project policy");
        let permissions = match core.permission_roles.get(&project) {
            Some(roles) => roles.as_ref(),
            None => &[],
        };
        let templates = match core.template_overrides.get(&project) {
            Some(entries) => entries.as_ref(),
            None => &[],
        };
        let name = core.names.get(&project).expect("project policy has a name").clone();
        let value =
            crate::admission::policy::snapshot(policy, permissions, templates).expect("configured policy snapshot");
        rows.push(people::Stored::Policy { project, name, value });
        let mut holdings = List::with_capacity(env.limits.people.holdings);
        for owner in &owners {
            if owner.project != project {
                continue;
            }
            let person = *identities.get(&owner.identity).expect("configured owner person seeded");
            holdings.push(people::Holding { person, role: people::Role::Owner }).expect("configured owner roster");
        }
        rows.push(people::Stored::Roles { project, holdings: holdings.into_boxed() });
    }
    rows
}
