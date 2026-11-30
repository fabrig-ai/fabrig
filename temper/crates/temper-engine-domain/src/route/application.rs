//! The engine's application port: start, settings, and application replies.
use super::{Decision, Delivery, Domain, Env, Limits, emit, forge_route};
use jig_domain_brief as brief;
use jig_domain_core as core;
use jig_domain_core::{
    engine::application::{In, Out},
    start::Phase,
};

pub(super) fn step(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, input: In) {
    // `route_into` checks start refusal before giving this input to the engine.
    let project = match &input {
        In::Stopping => {
            domain.stopping = true;
            None
        }
        In::Settling => {
            domain.engine_settling = true;
            None
        }
        In::Period { project, .. } => Some(*project),
        In::Status { .. }
        | In::MoveRecipes { .. }
        | In::Charters(_)
        | In::Act { .. }
        | In::StartRecurring { .. }
        | In::PersonTask { .. }
        | In::Index { .. }
        | In::Recall { .. } => None,
    };
    let routed = forge_route::step_engine(domain, env, core::Event::Application(input));
    super::route_engine_requests(domain, env, decision, routed);
    if let Some(project) = project {
        super::standing::move_roles(domain, project, None);
    }
}

pub(super) fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, report: Out) {
    match report {
        Out::RequestRefused { request, problem } => {
            let _follow = forge_route::follow_make_refused(domain, request.raw(), problem.why);
            forge_route::way_catch_up::make_refused(domain, env, request.raw(), &problem);
        }
        Out::Numbered { commits } => {
            assert!(domain.restored_commits.replace(commits).is_none(), "one deployment header");
        }
        Out::SettingsRestored { .. }
        | Out::SettingsHead { .. }
        | Out::CaughtUp { .. }
        | Out::FundingPolicy { .. }
        | Out::FundingPeriod { .. }
        | Out::Status { .. } => {}
        Out::Start { phase } => {
            domain.start_phase = phase;
            domain.start_report = if phase.is_some() { Some(super::forge::Report::new(env.now)) } else { None };
            if let Some(phase) = phase {
                #[cfg(test)]
                domain.start_phases.push(phase);
                if phase == Phase::Open {
                    calendar(domain, env);
                }
            } else {
                domain.opened = true;
                if domain.rehearsal.is_some() {
                    domain.rehearsal = Some(true);
                }
                super::trials::restarted(domain);
            }
        }
        Out::Refused { failure: core::start::Failure::CharterRoom(failure), .. } => {
            domain.stop_start(crate::StartStop::Room(crate::room::engine_refusal(failure)));
        }
        Out::Refused { phase, failure } => {
            domain.stop_start(crate::StartStop::Core { phase: Some(phase), failure });
        }
        Out::Workers(workers) => {
            assert!(
                super::now(domain, crate::Request::Worker(crate::WorkerRequest::Settings(workers))),
                "worker table door reserved"
            );
        }
        Out::Catalogue { models } => {
            domain.catalogue_pending = true;
            let names = core::settings::model_names(&core::settings::catalogue::rows(&models));
            assert!(
                super::now(domain, crate::Request::Store(crate::StoreRequest::Catalogue { names })),
                "catalogue store door reserved"
            );
            assert!(
                super::now(domain, crate::Request::Party(crate::PartyRequest::Catalogue { models })),
                "catalogue clients door reserved"
            );
        }
        Out::Providers(providers) => emit(decision, &env.limits, Delivery::Providers(providers)),
        Out::BriefFailed { task, failure } => {
            let counts = match failure.fate {
                brief::GatherFate::Capacity => "capacity",
                brief::GatherFate::Transient => "transient",
                brief::GatherFate::Infrastructure => "infrastructure",
                brief::GatherFate::Permanent => "permanent",
            };
            super::diagnostics::emit(domain, crate::Fact::BriefFailed { task, counts, reason: failure.reason() });
        }
        Out::RecipesMoved { root, result } => super::work::moved(domain, env, decision, root, result),
        Out::ChartersRefused { project, revision, fault } => {
            super::diagnostics::emit(
                domain,
                crate::Fact::ProjectCharters(crate::ProjectChartersDiagnostic {
                    project,
                    revision,
                    fault: crate::ProjectChartersFault::Refused(fault),
                }),
            );
        }
        Out::RestoreRefused => {
            unreachable!("task escalation numbering is reserved at admission");
        }
        Out::Indexed { owner, lines, more } => {
            forge_route::status_route::notes_indexed(domain, env, owner, lines, more);
        }
        Out::Recalled { owner, entries, more: _ } => {
            forge_route::status_route::notes_recalled(domain, env, owner, entries);
        }
        Out::NotesRefused { owner, why: _ } => {
            forge_route::status_route::notes_refused(domain, env, owner);
        }
        Out::ProjectMade { .. } | Out::Drained | Out::Restarting { .. } | Out::Acted { .. } => {
            unreachable!("application output is held")
        }
    }
}

pub(super) fn held(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, report: Out) {
    match report {
        Out::FundingPolicy { .. } => {}
        Out::ProjectMade { project, .. } => emit(decision, &env.limits, Delivery::ProjectMade { project }),
        Out::Drained => emit(decision, &env.limits, Delivery::Drained),
        Out::Restarting { wait } => emit(decision, &env.limits, Delivery::Restarting { wait }),
        Out::Acted { to, outcome } => {
            let token = to.into_token();
            if let Some(key) = domain.making_replies.remove(&token) {
                super::making::acted(domain, key, outcome);
            } else if domain.playground_replies.contains_key(&token) {
                super::playground::acted(domain, env, decision, token, outcome);
            } else {
                unreachable!("act reply belongs to making or the playground");
            }
        }
        Out::Numbered { .. }
        | Out::Start { .. }
        | Out::Refused { .. }
        | Out::RequestRefused { .. }
        | Out::BriefFailed { .. }
        | Out::RestoreRefused
        | Out::Workers(_)
        | Out::Providers(_)
        | Out::SettingsRestored { .. }
        | Out::SettingsHead { .. }
        | Out::CaughtUp { .. }
        | Out::FundingPeriod { .. }
        | Out::Status { .. }
        | Out::Catalogue { .. }
        | Out::RecipesMoved { .. }
        | Out::ChartersRefused { .. }
        | Out::Indexed { .. }
        | Out::Recalled { .. }
        | Out::NotesRefused { .. } => {
            unreachable!("application output is now")
        }
    }
}

fn calendar(domain: &mut Domain, env: &Env<Limits>) {
    for index in 0..domain.engine.core().projects.len() {
        let project = *domain.engine.core().projects.get(index).expect("bounded core project");
        let period = domain.engine.core().period(project);
        if let Some(row) = domain.engine.core().tasks.funding(jig_domain_tasks::Funder::Period { project, period })
            && let Some(times) = row.period
        {
            super::calendar::route(
                domain,
                env,
                temper_engine_domain_calendar::Event::Restored {
                    project,
                    period,
                    began: times.began,
                    next: times.next,
                },
                None,
            );
        }
    }
}

#[cfg(test)]
mod catalogue_tests;
