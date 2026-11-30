//! The core's held outputs, each released after its decision commits
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{Decision, Delivery, Domain, Env, Limits, emit};
use jig_domain_core as core;
use jig_domain_core::engine::party;

pub(crate) fn held(held: core::Held) {
    match held {
        core::Held::Application(_) => unreachable!("application reports cross the engine port"),
        core::Held::Hosting(_)
        | core::Held::ReadUsage { .. }
        | core::Held::ReadList { .. }
        | core::Held::Sources { .. }
        | core::Held::PauseWorker { .. }
        | core::Held::CheckSource { .. }
        | core::Held::SignOutSource { .. }
        | core::Held::Grant { .. }
        | core::Held::Acknowledge { .. }
        | core::Held::AcknowledgePart { .. }
        | core::Held::AcknowledgeTurn { .. }
        | core::Held::Cancel { .. }
        | core::Held::Inbound { .. }
        | core::Held::Relay { .. }
        | core::Held::Assign { .. }
        | core::Held::TaskTerminalAcknowledged { .. }
        | core::Held::TaskPartKept { .. }
        | core::Held::PartBusy { .. }
        | core::Held::TaskTurnKept { .. }
        | core::Held::Refuse { .. }
        | core::Held::TurnBusy { .. }
        | core::Held::StopRun { .. } => unreachable!("held host deliveries cross the engine port"),
        core::Held::Store(_) => {
            unreachable!("store loads cross the engine port (jig/docs/design/domain/engine/vocabulary.md, 2.4)")
        }
        core::Held::Connector(_, _) => unreachable!("connector releases use the engine port"),
        core::Held::Party(_) | core::Held::Resume(_) => {
            unreachable!("party outputs and resumptions cross the engine port")
        }
    }
}

pub(crate) fn party_held(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, output: party::Out) {
    match output {
        party::Out::NeedArrived { party, project, needs, .. } => {
            let name = domain.engine.core().project_name(project).expect("a need belongs to a project");
            let (topic, payload) = crate::push::words(project, needs, name);
            for push in domain.forge.pushes(party, &topic, &payload) {
                emit(decision, &env.limits, Delivery::Push(push));
            }
        }
        party::Out::PublicRead { reply, answer } => {
            emit(decision, &env.limits, Delivery::Public { reply, answer, admitted: true });
        }
        party::Out::SourceSignedOut { to, channel, name, result } => {
            emit(decision, &env.limits, Delivery::SourceSignedOut { to, channel, name, result });
        }
        party::Out::Reply { to, reply } => {
            let token = to.into_token();
            let to = skein_lib::ReplyTo::new(token);
            if domain.playground_replies.contains_key(&token) {
                super::playground::reply(domain, env, decision, token, reply);
            } else {
                emit(decision, &env.limits, Delivery::WebReply { to, reply });
            }
        }
        party::Out::CarriedUnused { number } => emit(decision, &env.limits, Delivery::CarriedUnused { number }),
        party::Out::Result { person, task, words } => {
            emit(decision, &env.limits, Delivery::Result { person, task, words });
        }
        party::Out::Read { reply, answer } => super::kinds::revision_answer(domain, env, decision, reply, answer),
        party::Out::Delivery { watcher, document } => {
            emit(decision, &env.limits, Delivery::Document { watcher, document });
        }
        party::Out::WatchEnded { watcher, why } | party::Out::ApplicationWatchEnded { watcher, why, .. } => {
            emit(decision, &env.limits, Delivery::WatchEnded { watcher, why });
        }
        party::Out::Applied { to, token, .. } => {
            let right = to.into_token();
            let to = skein_lib::ReplyTo::new(right);
            if domain.playground_replies.contains_key(&right) {
                let outcome = domain.forge.application_answer(token);
                super::playground::adopted(domain, right, outcome);
            } else {
                emit(
                    decision,
                    &env.limits,
                    Delivery::Application { to, outcome: super::applications::answer(domain, token) },
                );
            }
        }
        party::Out::ApplicationDelivery { .. } => {
            unreachable!("application delivery is taken where it is made (panels.rs)")
        }
        party::Out::SignInRefused { .. } | party::Out::WatchRefused { .. } | party::Out::RunText { .. } => {
            unreachable!("immediate party output must not be held")
        }
    }
}
