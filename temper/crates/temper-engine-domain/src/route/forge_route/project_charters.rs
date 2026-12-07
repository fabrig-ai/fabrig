//! Give jig the project's charter set (temper/docs/design/domain/agent/project-charters.md, 3–4).
use alloc::boxed::Box;
use jig_domain_core::ProjectCharters;
use jig_domain_core::engine::application;
use skein_lib::Env;
use temper_engine_domain_settings::project_charters::{has_ways, read};

use super::{Decision, Domain, Limits, forge, role_files};
use crate::{Delivery, Fact, ProjectChartersDiagnostic};

pub(super) fn moved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: &forge::DotTemperRevision) {
    if let forge::InForce::Revision(_) = domain.forge.temper_in_force(row.project) {
        take_revision(domain, env, decision, row);
    }
}

fn take_revision(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: &forge::DotTemperRevision) {
    let offered = has_ways(row) || role_files::has_files(row);
    if offered || domain.work_settings.newest(row.project) != 0 {
        let set = read(&domain.forge, row, offered);
        give(domain, env, decision, set, role_files::followers(row));
    }
}

/// A way's creation can use only the set at the revision it resolves.
pub(in crate::route) fn ensure(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    project: u32,
    revision: u64,
) {
    if revision == 0 || domain.work_settings.newest(project) == revision {
        return;
    }
    let row = domain.forge.temper_revision(project).expect("the work resolved an own revision");
    let set = read(&domain.forge, row, true);
    let followers = role_files::followers(row);
    give(domain, env, decision, set, followers);
}

pub(crate) fn begin_restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    if let Some(project) = next(domain, 0) {
        resume(env, decision, Some(project));
    } else {
        switch_store(env, decision);
    }
}

/// Each backfill gets its own decision after the forge has judged its trees;
/// the store switches only once these decisions are durable.
pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    if domain.stopping || domain.settling.active() {
        return;
    }
    if let Some(project) = project {
        let forge::InForce::Revision(row) = domain.forge.temper_in_force(project) else {
            unreachable!("the revision in force waits for this backfill");
        };
        let set = read(&domain.forge, row, true);
        let followers = role_files::followers(row);
        give(domain, env, decision, set, followers);
        resume(env, decision, next(domain, project));
    } else {
        switch_store(env, decision);
    }
}

fn next(domain: &Domain, mut after: u32) -> Option<u32> {
    while let Some(row) = domain.forge.next_temper_revision(after) {
        if let forge::InForce::Revision(current) = domain.forge.temper_in_force(row.project)
            && (has_ways(current) || role_files::has_files(current))
            && current.number != domain.work_settings.newest(row.project)
        {
            return Some(row.project);
        }
        after = row.project;
    }
    None
}

fn resume(env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    super::emit(decision, &env.limits, Delivery::Resume(crate::StartResume::ProjectCharters(project)));
}

fn switch_store(env: &Env<Limits>, decision: &mut Decision) {
    super::emit(decision, &env.limits, Delivery::EngineStore(jig_domain_core::engine::store::Out::Switch));
}

fn give(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    set: Result<Option<ProjectCharters>, ProjectChartersDiagnostic>,
    followers: Box<[Box<[u8]>]>,
) {
    match set {
        Ok(Some(set)) => {
            let input = application::In::Charters { set, followers };
            let out = super::step_engine(domain, env, jig_domain_core::Event::Application(input));
            crate::route::route_engine_requests(domain, env, decision, out);
        }
        Ok(None) => {}
        Err(fault) => super::super::diagnostics::emit(domain, Fact::ProjectCharters(fault)),
    }
}
