//! Give jig the project's charter set (temper/docs/design/domain/agent/project-charters.md, 3–4).
use alloc::boxed::Box;
use jig_domain_contract::{Up, lifecycle};
use jig_domain_core::ProjectCharters;
use jig_domain_core::engine::application;
use skein_lib::Env;
use temper_engine_domain_settings::project_charters::{has_ways, read};

use super::{Decision, Domain, Limits, forge};
use crate::{Delivery, Fact, ProjectChartersDiagnostic};

pub(super) fn moved(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, row: &forge::DotTemperRevision) {
    let offered = has_ways(row);
    if offered || domain.work_settings.newest(row.project) != 0 {
        let set = read(&domain.forge, row, offered);
        give(domain, env, decision, set);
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
    give(domain, env, decision, set);
}

pub(super) fn begin_restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    if let Some(project) = next(domain, 0) {
        resume(env, decision, Some(project));
    } else {
        restored(domain);
    }
}

/// Each backfill gets its own decision; the core advances past the forge only
/// once the last of these decisions is durable.
pub(crate) fn restore(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    if domain.stopping || domain.settling.active() {
        return;
    }
    if let Some(project) = project {
        let row = domain.forge.temper_revision(project).expect("the loaded revision waits for this backfill");
        let set = read(&domain.forge, row, true);
        give(domain, env, decision, set);
        resume(env, decision, next(domain, project));
    } else {
        restored(domain);
    }
}

fn next(domain: &Domain, mut after: u32) -> Option<u32> {
    while let Some(row) = domain.forge.next_temper_revision(after) {
        if has_ways(row) && row.number != domain.work_settings.newest(row.project) {
            return Some(row.project);
        }
        after = row.project;
    }
    None
}

fn resume(env: &Env<Limits>, decision: &mut Decision, project: Option<u32>) {
    super::emit(decision, &env.limits, Delivery::Resume(crate::StartResume::ProjectCharters(project)));
}

fn restored(domain: &mut Domain) {
    crate::route::forge_up(domain, Up::Lifecycle(lifecycle::Up::Done { stage: forge::RestartStage::Restored }));
}

fn give(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    set: Result<Option<ProjectCharters>, ProjectChartersDiagnostic>,
) {
    match set {
        Ok(Some(set)) => {
            let input = application::In::Charters { set, followers: Box::new([b"triager".as_slice().into()]) };
            let out = super::step_engine(domain, env, jig_domain_core::Event::Application(input));
            crate::route::route_engine_requests(domain, env, decision, out);
        }
        Ok(None) => {}
        Err(fault) => super::super::diagnostics::emit(domain, Fact::ProjectCharters(fault)),
    }
}
