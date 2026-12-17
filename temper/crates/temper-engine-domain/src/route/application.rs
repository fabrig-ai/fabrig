//! The engine's application port: start, settings, and application replies.
use super::{Decision, Delivery, Domain, Env, Limits, Work, emit, forge, forge_route};
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core::engine::{
    Peer,
    application::{EraseCharterNotesFailure, Facts, FundingPeriod, In, Out, Read},
    party, store,
};
use jig_domain_core_vocabulary::brief;
use skein_lib::{Decimal, Queue, Token, bytes};
use temper_engine_domain_calendar as calendar;

const DRAFTER_NOTES_OWNER: Token = Token::new(u64::MAX);

/// Local, bounded answers take no load or continuation and advance no engine work.
pub(super) fn facts(domain: &mut Domain, env: &Env<Limits>, read: Read) -> Facts {
    let reply = super::internal(u64::MAX);
    let mut out =
        crate::engine::step(&mut domain.engine, env, core::Event::Party(party::In::ReadFacts { reply, read }));
    let Some(core::Request::Held(Peer::Application(Out::Facts { reply: answered, facts }))) = out.pop() else {
        unreachable!("facts answer their in-process read");
    };
    assert!(super::internal(u64::MAX) == answered && out.is_empty(), "facts do not advance work");
    facts
}

pub(super) fn step(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, input: In) {
    // `route_into` checks start refusal before giving this input to the engine.
    match &input {
        In::Stopping => domain.stopping = true,
        In::Settling => domain.engine_settling = true,
        In::Period { .. }
        | In::Status { .. }
        | In::MoveRecipes { .. }
        | In::Charters { .. }
        | In::Act { .. }
        | In::StartRecurring { .. }
        | In::PersonTask { .. }
        | In::Index { .. }
        | In::Recall { .. }
        | In::EraseCharterNotes { .. } => {}
        In::EntranceJudged { .. } => unreachable!("the act answers its own ask"),
    }
    let routed = forge_route::step_engine(domain, env, core::Event::Application(input));
    super::route_engine_requests(domain, env, decision, routed);
}

pub(super) fn judge_act(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    input: core::Event,
    kinds: Box<[crate::KindValue]>,
) {
    let routed = judged_act_outputs(domain, env, input, kinds);
    super::route_engine_requests(domain, env, decision, routed);
}

/// Keep the decoded kinds with their act until its own entrance is judged.
pub(crate) fn judged_act_outputs(
    domain: &mut Domain,
    env: &Env<Limits>,
    input: core::Event,
    kinds: Box<[crate::KindValue]>,
) -> Queue<core::Request> {
    let uses_kinds = match &input {
        core::Event::Party(party::In::Act { carrying, .. }) => match carrying {
            Some(core::Carrying::Settings(_) | core::Carrying::Proposed(_)) => true,
            Some(core::Carrying::Model(_) | core::Carrying::Key(_) | core::Carrying::Application { .. }) | None => {
                false
            }
        },
        core::Event::Hosting(core::engine::host::Hosting::Act { .. }) => true,
        core::Event::Party(_)
        | core::Event::Hosting(_)
        | core::Event::Store(_)
        | core::Event::Account(_)
        | core::Event::Application(_)
        | core::Event::Resume(_)
        | core::Event::Host(..)
        | core::Event::Connector(..) => {
            unreachable!("only acts have typed kinds at the entrance")
        }
    };
    let mut routed = forge_route::step_engine(domain, env, input);
    if let Some(core::Request::AskApplication(_)) = routed.iter().next() {
        let Some(core::Request::AskApplication(ask)) = routed.pop() else { unreachable!("the act asked") };
        assert!(routed.is_empty(), "the ask belongs to this act alone");
        let typed = if uses_kinds { kinds.as_ref() } else { &[] };
        let verdict = super::entrance_verdict(domain, &ask, typed);
        if uses_kinds {
            domain.kinds = kinds;
        }
        routed = forge_route::step_engine(
            domain,
            env,
            core::Event::Application(In::EntranceJudged { reply: ask.reply, verdict }),
        );
    }
    routed
}

// Revision writes can precede their head notice in the same engine batch.
// Pair each limit-settings edit with the accepted head, not the preceding one.
pub(super) fn keep_head(domain: &mut Domain, outputs: &Queue<core::Request>) {
    for output in outputs {
        if let core::Request::Now(Peer::Application(
            Out::SettingsHead { revision, .. } | Out::SettingsRestored { revision, .. },
        )) = output
        {
            domain.settings_head = *revision;
        }
    }
}

#[expect(clippy::too_many_lines, reason = "application port reports are matched in one place")]
pub(super) fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, report: Out) {
    match report {
        Out::RequestRefused { request, problem } => {
            domain.landing.refused(request.raw(), problem.why);
            let _follow = forge_route::follow_make_refused(domain, request.raw(), problem.why);
            forge_route::way_catch_up::make_refused(domain, env, request.raw(), &problem);
        }
        Out::RunSettingsRefused { to, words } => {
            super::host_route::rendered(domain, to, core::SettledAnswer::Host { error: true, body: words });
        }
        Out::Numbered { commits } => {
            assert!(domain.restored_commits.replace(commits).is_none(), "one deployment header");
        }
        Out::SettingsRestored { revision: _, kept, unnamed, charters, catalogue } => {
            domain.settings_kept = kept;
            domain.settings_unnamed = unnamed;
            domain.give_deployment_charters(&charters, &catalogue);
        }
        Out::SettingsHead { charters, catalogue, .. } => domain.give_deployment_charters(&charters, &catalogue),
        Out::SettingsBrought(brought) => domain.settings_brought = *brought,
        Out::SoleOwner { person } => sole_owner(domain, person),
        Out::CaughtUp { connector } => {
            domain.caught_up.insert(connector).expect("one catch-up per configured connector");
        }
        Out::FundingPolicy { project, period_spend } => keep_policy(domain, env, project, period_spend),
        Out::FundingPeriod { project, period } => funding_period(domain, env, project, period),
        Out::Status { .. } => unreachable!("status is taken by the synchronous exchange"),
        Out::Start { phase } => {
            assert!(super::now(domain, crate::Request::Start { phase }), "start report fits the door");
            domain.door_count = domain.door_count.checked_add(1).expect("bounded immediate start reports");
            domain.start_phase = phase;
            domain.start_report = if phase.is_some() { Some(forge::Report::new(env.now)) } else { None };
            #[cfg(test)]
            if let Some(phase) = phase {
                domain.start_phases.push(phase);
            }
            if phase.is_none() {
                super::trials::restarted(domain, env);
                domain.opened = true;
                forge_route::role_files::started(domain);
                domain.work.push(Work::Engine(core::Event::Application(In::EraseCharterNotes {
                    owner: DRAFTER_NOTES_OWNER,
                    charter: super::trials::DRAFTER_CHARTER,
                })));
                if let Some(rehearsal) = &mut domain.rehearsal {
                    rehearsal.opened = true;
                }
            }
        }
        Out::Refused { failure: core::start::Failure::CharterRoom(failure), .. } => {
            domain.stop_start(crate::StartStop::Room(crate::room::engine_refusal(failure)));
        }
        Out::Refused { phase, failure } => {
            domain.stop_start(crate::StartStop::Core { phase: Some(phase), failure });
        }
        Out::Workers(workers) => {
            super::warm_jobs::workers(domain, &workers);
            assert!(
                super::now(domain, crate::Request::Worker(crate::WorkerRequest::Settings(workers))),
                "worker table door reserved"
            );
        }
        Out::Catalogue { models } => {
            domain.catalogue_pending = true;
            domain.models = core::settings::catalogue::rows(&models);
            domain.catalogue.clone_from(&models);
            let names = core::settings::model_names(&domain.models);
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
        Out::Read { .. } | Out::Facts { .. } | Out::TaskWatch(_) => unreachable!("application read answers are held"),
        Out::ProjectMade { .. }
        | Out::Drained
        | Out::Restarting { .. }
        | Out::Acted { .. }
        | Out::CharterNotesErased { .. } => {
            unreachable!("application output is held")
        }
    }
}

pub(super) fn held(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, report: Out) {
    match report {
        Out::FundingPolicy { project, period_spend } => keep_policy(domain, env, project, period_spend),
        Out::ProjectMade { project, period } => {
            keep_period(domain, project, period);
            emit(decision, &env.limits, Delivery::ProjectMade { project });
        }
        Out::Read { reply, answer, facts } => {
            let token = reply.into_token();
            if let Some(pending) = domain.file_uploads.remove(&token) {
                super::sent_files::visible(domain, env, decision, pending, &answer);
            } else if let Some(pending) = domain.copy_reads.remove(&token) {
                super::copy_read::answered(domain, env, decision, pending, *answer, facts);
            } else if let Some(pending) = domain.decided_reads.remove(&token) {
                crate::decided::answered(domain, env, decision, pending, *answer, facts);
            } else if super::playground::tours::need_answered(domain, token, facts.as_deref(), env.wall) {
                // The tour owns this observation, including its answer after a reset.
            } else if let Some(read) = domain.tours.reads.remove(&token) {
                super::playground::tours::read_answered(domain, env, decision, read, &answer);
            } else if domain.status_reading.contains_key(&token) {
                forge_route::status_route::read_answered(domain, env, token, *answer, facts);
            } else if super::page_reads::waiting(domain, token) {
                super::page_reads::answered(domain, env, decision, token, (*answer, facts));
            } else if domain.view_reads.contains_key(&token) {
                super::ways::view::answered(domain, env, decision, skein_lib::ReplyTo::new(token), *answer);
            } else if domain.revision_reads.contains_key(&token) {
                super::kinds::revision_answered(domain, env, decision, token, *answer, facts);
            } else {
                super::see::person_named(domain, skein_lib::ReplyTo::new(token), *answer, facts);
            }
        }
        Out::TaskWatch(watch) => super::trials::watched(domain, env, watch),
        Out::Facts { .. } => unreachable!("facts are taken by the synchronous exchange"),
        Out::Drained => emit(decision, &env.limits, Delivery::Drained),
        Out::CharterNotesErased { owner, scopes, notes, result } => {
            assert!(owner == DRAFTER_NOTES_OWNER, "only the start asks to erase a charter's notes");
            super::diagnostics::emit(
                domain,
                crate::Fact::DrafterNotes { line: drafter_notes_line(scopes, notes, result) },
            );
        }
        Out::Restarting { wait } => emit(decision, &env.limits, Delivery::Restarting { wait }),
        Out::Acted { to, outcome } => {
            let token = to.into_token();
            if let Some(key) = domain.making_replies.remove(&token) {
                super::making::acted(domain, key, outcome);
            } else if domain.role_files.awaiting(token) {
                emit(decision, &env.limits, Delivery::RoleActed { reply: token, outcome: Box::new(outcome) });
            } else if domain.playground_calls.awaiting(&token) {
                super::playground::acted(domain, env, decision, token, outcome);
            } else {
                unreachable!("act reply belongs to making, roles or the playground");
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
        | Out::SettingsBrought(_)
        | Out::RunSettingsRefused { .. }
        | Out::CaughtUp { .. }
        | Out::FundingPeriod { .. }
        | Out::SoleOwner { .. }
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

fn drafter_notes_line(scopes: u64, notes: u64, result: Result<(), EraseCharterNotesFailure>) -> Box<[u8]> {
    use EraseCharterNotesFailure as Failure;
    if let Err(failure) = result {
        let why: &[u8] = match failure {
            Failure::Busy => b"notes are busy",
            Failure::Stopping => b"engine is stopping",
            Failure::InvalidPage => b"store returned an invalid page or task record",
            Failure::Load(store::Failure::Busy) => b"store load was busy",
            Failure::Load(store::Failure::Gone) => b"store load was gone",
            Failure::Load(store::Failure::TooLinked { .. }) => b"store load had too many joins",
            Failure::Load(store::Failure::TurnProblem { .. }) => b"store load found a turn problem",
            Failure::Load(store::Failure::Unread) => b"store load was unreadable",
            Failure::Load(store::Failure::Failed) => b"store load failed",
        };
        return bytes::concat(&[b"drafter notes: cleanup failed: ", why]);
    }
    bytes::concat(&[
        b"drafter notes: erased ",
        Decimal::of(scopes).as_bytes(),
        if scopes == 1 { b" scope, " } else { b" scopes, " },
        Decimal::of(notes).as_bytes(),
        if notes == 1 { b" note" } else { b" notes" },
    ])
}

#[cfg(test)]
#[test]
fn drafter_notes_reports_counts_or_the_failure() {
    for (scopes, notes, result, want) in [
        (1, 1, Ok(()), b"drafter notes: erased 1 scope, 1 note".as_slice()),
        (0, 0, Ok(()), b"drafter notes: erased 0 scopes, 0 notes".as_slice()),
        (
            2,
            3,
            Err(EraseCharterNotesFailure::Load(store::Failure::Busy)),
            b"drafter notes: cleanup failed: store load was busy".as_slice(),
        ),
    ] {
        assert_eq!(drafter_notes_line(scopes, notes, result).as_ref(), want);
    }
}

fn sole_owner(domain: &mut Domain, person: Option<u64>) {
    domain.sole_owner = person;
    // The engine tells the owner at open, after the forge's restore links.
    domain.work.push(Work::Forge(forge::Event::Owner { party: person }));
}

fn funding_period(domain: &mut Domain, env: &Env<Limits>, project: u32, period: FundingPeriod) {
    let renewal =
        if let Some(before) = domain.funding_periods.get(&project) { before.number < period.number } else { true };
    keep_period(domain, project, period);
    if renewal {
        forge_route::role_files::queue(domain, project, true);
    }
    if !domain.opened {
        super::calendar::route(
            domain,
            env,
            calendar::Event::Restored { project, period: period.number, began: period.began, next: period.next },
            None,
        );
    }
}

fn keep_policy(domain: &mut Domain, env: &Env<Limits>, project: u32, period_spend: Option<u64>) {
    match period_spend {
        Some(spend) => {
            domain.period_spend.insert(project, spend).expect("one policy per project");
        }
        None => {
            let _policy = domain.period_spend.remove(&project);
            let _period = domain.funding_periods.remove(&project);
            super::calendar::route(domain, env, calendar::Event::Released { project }, None);
        }
    }
}

fn keep_period(domain: &mut Domain, project: u32, period: FundingPeriod) {
    domain.funding_periods.insert(project, period).expect("one current period per project");
}

#[cfg(test)]
mod catalogue_tests;
