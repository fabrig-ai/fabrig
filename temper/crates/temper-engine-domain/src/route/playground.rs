//! The person's playground acts and the deployment's reset (temper/docs/design/protocol/setup/playground.md).
use super::{Decision, Delivery, Domain, Env, Limits, Work, core, emit, forge, people};
use alloc::boxed::Box;

mod site;
pub(crate) mod tours;
use jig_domain_core::engine::application;
use skein_lib::Token;

use temper_engine_domain_settings::playground;
pub(crate) use temper_engine_domain_settings::playground::{Context, Signer, Start};

fn held_account(domain: &mut Domain, env: &Env<Limits>) -> Option<u32> {
    let provider = domain.forge.playground_config()?.provider;
    let application::Facts::DeploymentAccount(account) =
        super::application::facts(domain, env, application::Read::DeploymentAccount { provider })
    else {
        unreachable!("one held account per deployment read")
    };
    account
}

pub(super) fn revision(domain: &mut Domain, facts: &jig_domain_contract::settings::Facts) {
    domain.playground_chat_grace = playground::chat_grace(facts);
}

pub(crate) fn start(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, request: Token, forge: u16) {
    if domain.playground_calls.start().is_some() {
        return;
    }
    let Some((context, party)) = domain.playground_calls.context_mut(&request) else { return };
    let signer = Signer { sign_in: context.sign_in, key: context.key, party: *party };
    let carried = context.carried.take();
    let account = held_account(domain, env);
    domain.playground_calls.begin(Start { request, forge, signer, account, project: None });
    if account.is_some() {
        if let Some(carried) = carried {
            emit(decision, &env.limits, Delivery::CarriedUnused { number: carried.number });
        }
        project(domain, env, decision);
    } else if let Some(carried) = carried {
        let provider = domain.forge.playground_config().expect("configured playground").provider;
        let work = domain.playground_calls.add_account(provider, carried);
        domain.work.push(work);
    } else {
        fail(domain, forge::StartFailure::Account);
    }
}
fn progress(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    let start = domain.playground_calls.start().expect("active start");
    if let Some(row) = domain.forge.playground_progress(start.project, start.account) {
        super::save(decision, &env.limits, crate::Write::Save(crate::Record::Forge { row: Box::new(row) }));
    }
}
fn project(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    progress(domain, env, decision);
    let Some(policy) = domain.playground_policy else {
        fail(domain, forge::StartFailure::Adoption);
        return;
    };
    let story = &domain.forge.playground_config().expect("configured playground").story;
    if let Some(work) = domain.playground_calls.make_project(policy, &story.project) {
        domain.work.push(work);
    } else {
        fail(domain, forge::StartFailure::Adoption);
    }
}
fn fail(domain: &mut Domain, why: forge::StartFailure) {
    if let Some(start) = domain.playground_calls.take_start() {
        domain.work.push(Work::Forge(forge::Event::PlaygroundFailed { request: start.request, why }));
    }
}
pub(crate) fn reply(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    reply: people::Reply,
) {
    let current = domain.forge.playground_request();
    match domain.playground_calls.start_reply(current, token, reply) {
        None => {}
        Some(playground::StartReply::Account) => {
            let account = held_account(domain, env);
            domain.playground_calls.start_mut().expect("start").account = account;
            project(domain, env, decision);
        }
        Some(playground::StartReply::Project { account, project }) => {
            progress(domain, env, decision);
            let work = domain.playground_calls.set_uses(account, project);
            domain.work.push(work);
        }
        Some(playground::StartReply::Lay) => lay(domain, env),
        Some(playground::StartReply::Prelude(_)) => unreachable!("no prelude routed by the root"),
        Some(playground::StartReply::Failed(why)) => fail(domain, why),
    }
}

fn lay(domain: &mut Domain, env: &Env<Limits>) {
    let Some(site) = site::read(domain, env) else {
        fail(domain, forge::StartFailure::Adoption);
        return;
    };
    domain.playground_calls.finish();
    assert!(crate::domain::now(domain, crate::Request::LayPlayground(Box::new(site))), "room in the root's door");
}

pub(crate) fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &Decision) -> bool {
    if let Some(start) = domain.playground_calls.start()
        && Some(start.request) != domain.forge.playground_request()
    {
        domain.playground_calls.finish();
        return false;
    }
    !domain.stopping && !domain.settling.active() && tours::observe(domain, env, decision)
}

pub(crate) fn done(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, request: Token, success: bool) {
    if let Some(context) = domain.playground_calls.take_context(&request)
        && success
        && let Some(carried) = context.carried
    {
        emit(decision, &env.limits, Delivery::CarriedUnused { number: carried.number });
    }
}
pub(crate) fn reset(domain: &mut Domain, key: [u8; 16], act: forge::ResetAct) {
    playground::reset(
        &mut domain.playground_calls,
        &mut domain.work,
        domain.config.forge_connector,
        domain.playground_chat_grace,
        key,
        act,
    );
}
pub(crate) fn acted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    outcome: people::Outcome,
) {
    if let Some(why) = playground::acted(&mut domain.playground_calls, &mut domain.work, token, outcome) {
        emit(decision, &env.limits, Delivery::PlaygroundNote { line: why.into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::resume_fixture as fixture;
    use playground::Reply;

    #[test]
    fn late_start_answers_do_not_advance_a_later_start() {
        for phase in [Reply::Account, Reply::Project, Reply::Uses] {
            let limits = fixture::limits();
            let mut domain = Domain::new(fixture::config(71), &limits).expect("root fixture");
            let signer = Signer { sign_in: 3, party: 4, key: [1; 16] };
            domain.playground_calls.begin(Start {
                signer,
                request: Token::new(1),
                forge: 1,
                account: Some(1),
                project: Some(2),
            });
            let token = domain.playground_calls.reply_to(phase).into_token();
            let request = Token::new(2);
            domain.playground_calls.begin(Start { request, signer, forge: 1, account: Some(1), project: Some(2) });
            let before = domain.work.len();
            let env = Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits };
            let mut decision = Decision::decide(&mut domain.journal, &limits.journal);
            reply(&mut domain, &env, &mut decision, token, people::Reply::Refused(people::Refusal::NotOffered));
            assert_eq!(domain.playground_calls.start().expect("later start remains active").request, request);
            assert_eq!(domain.work.len(), before);
            assert!(!domain.playground_calls.awaiting(&token));
        }
    }
}
