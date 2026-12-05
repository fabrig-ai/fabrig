//! The core's held outputs, each released after its decision commits
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{Decision, Delivery, Domain, Env, Limits, emit};
use jig_domain_core::engine::party;

pub(crate) fn party_held(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, output: party::Out) {
    match output {
        party::Out::NeedArrived { party, project, needs, project_name, .. } => {
            let Some(name) = project_name else { return };
            let (topic, payload) = temper_engine_domain_translate::push::words(project, needs, &name);
            for push in domain.forge.pushes(party, &topic, &payload) {
                emit(decision, &env.limits, Delivery::Push(push));
            }
        }
        party::Out::PublicRead { reply, answer } => {
            emit(decision, &env.limits, Delivery::Public { reply, answer });
        }
        party::Out::SourceSignedOut { to, channel, name, result } => {
            emit(decision, &env.limits, Delivery::SourceSignedOut { to, channel, name, result });
        }
        party::Out::Reply { to, reply } => {
            let token = to.into_token();
            if domain.milestone_replies.remove(&token) {
                return;
            }
            let to = skein_lib::ReplyTo::new(token);
            if domain.playground_calls.awaiting(&token) {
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
            if domain.milestone_replies.remove(&right) {
                return;
            }
            let to = skein_lib::ReplyTo::new(right);
            if domain.playground_calls.awaiting(&right) {
                let outcome = domain.forge.application_answer(token);
                super::playground::applied(domain, right, outcome);
            } else if !super::publication::reply_pending(domain, env, decision, token, right) {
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
        party::Out::SignInRefused { .. }
        | party::Out::WatchRefused { .. }
        | party::Out::RunText { .. }
        | party::Out::CharterRoom { .. } => {
            unreachable!("immediate party output must not be held")
        }
    }
}
