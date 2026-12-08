//! Assemble or render the engine's host outputs at their journal mark
//! (`jig/docs/design/domain/engine/peers.md`, 4).
use super::{CallAnswer, Decision, Delivery, Domain, Env, Limits, emit, forge_route, relay_call};
use alloc::boxed::Box;
use jig_domain_core::{
    self as core,
    engine::host::{Assemble, Hosting},
};

pub(super) fn held(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, value: Assemble) {
    match value {
        Assemble::Answer { to, key, part, executors } => {
            let to = super::host_route::bind_jig(domain, to, key);
            let answer = forge_route::effect_answer(domain, key, &part);
            let right = to.into_token();
            super::host_route::kept(domain, right, &answer, executors);
            relay_call(domain, &env.limits, decision, skein_lib::ReplyTo::new(right), answer);
        }
        Assemble::Claimed(claimed) => {
            let assembled = crate::assemble::assemble(domain, *claimed);
            emit(decision, &env.limits, Delivery::Hosting(Box::new(Hosting::Assembled(assembled))));
        }
        Assemble::Refused { .. }
        | Assemble::CallRoomRefused { .. }
        | Assemble::Dropped { .. }
        | Assemble::ProofRestored { .. }
        | Assemble::ProofDropped { .. }
        | Assemble::Read { .. }
        | Assemble::Effect { .. }
        | Assemble::CharterRoom { .. }
        | Assemble::LoadedNote { .. }
        | Assemble::NoteBusy { .. } => unreachable!("immediate host assembly"),
    }
}

pub(crate) fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, value: Assemble) {
    match value {
        Assemble::Refused { to, tool, .. } => {
            super::host_route::refused(&env.limits, decision, to, tool);
        }
        Assemble::Dropped { task } => {
            drop(domain.job_workspaces.remove(&task));
            if let Some(parts) = domain.assignment_parts.remove(&task) {
                let section_bytes = crate::budget::section_bytes(&parts.sections);
                domain.release_bytes(section_bytes, "dropped assignment sections were held");
                domain.release_bytes(parts.transcript_bytes, "dropped assignment transcript was held");
            }
        }
        Assemble::Read { to, key, kind, answer, settings } => {
            let to = super::host_route::bind_jig(domain, to, key);
            match kind {
                core::reads::RunReadKind::RelatedTaskText => {
                    let core::reads::Answer::RelatedTaskText(answer) = *answer else {
                        unreachable!("related task read")
                    };
                    let repair = if let Ok(read) = answer.as_ref() {
                        domain.forge.copy_repair_progress(key.task, read.task)
                    } else {
                        None
                    };
                    super::host_route::read(domain, to, CallAnswer::TaskRead(answer, repair));
                }
                core::reads::RunReadKind::Models => {
                    let core::reads::Answer::Models(page) = *answer else { unreachable!("model inventory page") };
                    super::host_route::read(domain, to, CallAnswer::ModelRead(page));
                }
                core::reads::RunReadKind::Proposal => {
                    let answer = core::ProposalRead::from_read(*answer).expect("settings proposal answer");
                    super::see::proposal_answered(domain, to, answer);
                }
                core::reads::RunReadKind::Settings => {
                    let answer = core::SettingsAnswer::from_read(*answer).expect("settings answer");
                    super::host_route::settings(domain, to, Box::new(answer), settings);
                }
                core::reads::RunReadKind::Requester => {
                    super::see::person_answered(domain, to, temper_engine_domain_see::person::Part::Jig(*answer));
                }
            }
        }
        Assemble::Effect { to, key, part } => {
            let to = super::host_route::bind_jig(domain, to, key);
            let answer = CallAnswer::from_core(&part).expect("effect wait answer");
            relay_call(domain, &env.limits, decision, to, answer);
        }
        Assemble::CharterRoom { to, key, failure } => {
            let to = super::host_route::bind_jig(domain, to, key);
            let answer = core::SettledAnswer::Host { error: true, body: crate::room::engine_words(failure) };
            super::host_route::rendered(domain, to, answer);
        }
        Assemble::NoteBusy { to, key } => {
            let to = super::host_route::bind_jig(domain, to, key);
            relay_call(
                domain,
                &env.limits,
                decision,
                to,
                CallAnswer::NoteRefused(jig_domain_core_vocabulary::notes::Refusal::Busy),
            );
        }
        Assemble::ProofRestored { task, attempt, tools, project, requester, executor, contract } => {
            crate::link::keep_run(
                domain,
                task,
                crate::link::Run { attempt, project, requester, executor, contract, channel: None },
            );
            super::settings_parts::restored(domain, task, attempt, tools);
        }
        Assemble::ProofDropped { task, attempt } => {
            crate::link::drop_run(domain, task, attempt);
            super::settings_parts::dropped(domain, task, attempt);
        }
        Assemble::LoadedNote { .. } => unreachable!("checked recall takes its own same-step answer"),
        Assemble::CallRoomRefused { key, tool } => {
            super::diagnostics::emit(
                domain,
                crate::Fact::CallAdmissionRefused {
                    task: key.task,
                    attempt: key.attempt,
                    tool,
                    layer: "core-call-room",
                    reason: "named call has no record room",
                },
            );
        }
        Assemble::Claimed(_) | Assemble::Answer { .. } => unreachable!("held host assembly"),
    }
}
