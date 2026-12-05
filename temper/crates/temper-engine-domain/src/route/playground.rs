//! The person's playground acts and the deployment's reset (temper/docs/design/protocol/setup/playground.md).
use super::{Decision, Delivery, Domain, Env, Limits, Work, applications, core, emit, forge, people};
use alloc::boxed::Box;

pub(crate) mod arrival;
mod prelude;
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core::engine::application;
pub(crate) use prelude::{ArrivalAttempt, History};
pub(crate) use prelude::{arrived, arriving};
use skein_lib::{ReplyTo, Token};

/// Temper's chat template (temper/docs/design/protocol/configuration/README.md, 2).
const CHAT_TEMPLATE: u32 = 1;

use temper_engine_domain_settings::playground;
pub(crate) use temper_engine_domain_settings::playground::{Context, Reply, Signer, Start};

fn reply_to(domain: &mut Domain, phase: Reply) -> ReplyTo {
    domain.playground_calls.reply_to(phase)
}
fn key(original: [u8; 16], purpose: &[u8]) -> [u8; 16] {
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(b"temper playground start\0");
    hash.update(&original);
    hash.update(purpose);
    hash.finish().get(..16).expect("digest prefix").try_into().expect("16-byte key")
}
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
    for template in &facts.current.templates {
        if template.number == CHAT_TEMPLATE {
            domain.playground_chat_grace = template.grace;
            return;
        }
    }
    domain.playground_chat_grace = None;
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
        act(
            domain,
            Reply::Account,
            b"account",
            ApplicationScope::Own,
            Op::AccountChange {
                holder: people::AccountHolder::Deployment,
                change: people::AccountChange::AddKey {
                    provider: domain.forge.playground_config().expect("configured playground").provider,
                    join: None,
                    digest: carried.digest,
                },
            },
            Some(core::Carrying::Key(carried)),
        );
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
fn act(
    domain: &mut Domain,
    phase: Reply,
    purpose: &[u8],
    scope: ApplicationScope,
    op: Op,
    carrying: Option<core::Carrying>,
) {
    let start = domain.playground_calls.start().expect("active start");
    let sign_in = start.signer.sign_in;
    let key = key(start.signer.key, purpose);
    let reply_to = reply_to(domain, phase);
    domain.work.push(Work::Engine(jig_domain_core::Event::Party(jig_domain_core::engine::party::In::Act {
        act: Box::new(Act::one(Actor::Party { reply: reply_to, sign_in, key }, scope, op)),
        carrying,
        models: Box::new([]),
    })));
}
#[expect(clippy::disallowed_methods, reason = "the composition supplies story bytes; MakeProject takes a string")]
fn project(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision) {
    progress(domain, env, decision);
    let Some(policy) = domain.playground_policy else {
        fail(domain, forge::StartFailure::Adoption);
        return;
    };
    let story = &domain.forge.playground_config().expect("configured playground").story;
    let Ok(name) = ::core::str::from_utf8(&story.project) else {
        fail(domain, forge::StartFailure::Adoption);
        return;
    };
    let name = Box::from(name);
    act(
        domain,
        Reply::Project,
        b"project",
        ApplicationScope::Deployment,
        Op::MakeProject { name, policy, maker: None },
        None,
    );
}
fn fail(domain: &mut Domain, why: forge::StartFailure) {
    if let Some(start) = domain.playground_calls.take_start() {
        domain.playground_history = None;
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
    let (request, phase) = domain.playground_calls.take_reply(&token).expect("playground reply");
    if !live(domain, request) {
        return;
    }
    let outcome = match reply {
        people::Reply::Outcome(outcome) => Some(outcome),
        people::Reply::SignedIn { .. }
        | people::Reply::SignedOut
        | people::Reply::Again(_)
        | people::Reply::Full { .. }
        | people::Reply::Refused(_)
        | people::Reply::Signer(_) => None,
    };
    match phase {
        Reply::Account => {
            if let Some(people::Outcome::AccountKeyKept { .. }) = outcome {
                let account = held_account(domain, env);
                domain.playground_calls.start_mut().expect("start").account = account;
                project(domain, env, decision);
            } else {
                fail(domain, forge::StartFailure::Account);
            }
        }
        Reply::Project => {
            if let Some(people::Outcome::ProjectMade { project }) = outcome {
                let start = domain.playground_calls.start_mut().expect("start");
                start.project = Some(project);
                let account = start.account.expect("scripted account");
                progress(domain, env, decision);
                act(
                    domain,
                    Reply::Uses,
                    b"uses",
                    ApplicationScope::Own,
                    Op::AccountChange {
                        holder: people::AccountHolder::Deployment,
                        change: people::AccountChange::SetUses {
                            account,
                            uses: Some(Box::new([people::Use::Project(project)])),
                        },
                    },
                    None,
                );
            } else {
                fail(domain, forge::StartFailure::Adoption);
            }
        }
        Reply::Uses => {
            if let Some(people::Outcome::AccountChanged) = outcome {
                adopt(domain);
            } else {
                fail(domain, forge::StartFailure::Account);
            }
        }
        Reply::Adoption => fail(domain, forge::StartFailure::Adoption),
        Reply::Prelude => prelude::person(domain, outcome),
        Reply::Reset { .. } => unreachable!("people start reply"),
    }
}
fn adopt(domain: &mut Domain) {
    let start = domain.playground_calls.start().expect("start");
    let project = start.project.expect("playground project");
    let forge = start.forge;
    let host = domain.forge.record(forge).expect("playground forge").place.api.host.clone();
    let sign_in = start.signer.sign_in;
    let key = key(start.signer.key, b"adoption");
    let story = &domain.forge.playground_config().expect("configured playground").story;
    let adoption = forge::Adoption {
        project,
        home: true,
        forge,
        host,
        owner: story.owner.clone(),
        name: story.name.clone(),
        prefix: b"temper/".as_slice().into(),
        role: forge::Role::Owned,
        landing: story.landing.clone(),
        ci: true,
        checks: Box::new([]),
    };
    let reply_to = reply_to(domain, Reply::Adoption);
    applications::start(
        domain,
        applications::Admission {
            reply_to,
            sign_in,
            key,
            digest: skein_lib::sha256::digest(b"temper playground adoption"),
            scope: ApplicationScope::Project(project),
            carried: None,
        },
        crate::Application::Forge(forge::Ask::Adopt(adoption)),
    );
}
fn live(domain: &Domain, request: Option<Token>) -> bool {
    let Some(start) = domain.playground_calls.start() else { return false };
    request == Some(start.request) && domain.forge.playground_request() == request
}

pub(crate) fn applied(domain: &mut Domain, token: Token, answer: Option<forge::Answered>) {
    let (request, phase) = domain.playground_calls.take_reply(&token).expect("playground application reply");
    if !live(domain, request) {
        return;
    }
    match phase {
        Reply::Adoption => {
            if let Some(forge::Answered::Adopt(forge::ApplicationOutcome::Adopted(_))) = answer {
                prelude::adopted(domain);
            } else {
                fail(domain, forge::StartFailure::Adoption);
            }
        }
        Reply::Prelude => prelude::application(domain, answer),
        Reply::Account | Reply::Project | Reply::Uses | Reply::Reset { .. } => {
            unreachable!("playground application reply")
        }
    }
}

pub(crate) fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &Decision) -> bool {
    if let Some(start) = domain.playground_calls.start()
        && Some(start.request) != domain.forge.playground_request()
    {
        domain.playground_calls.finish();
        domain.playground_history = None;
        return false;
    }
    !domain.stopping
        && !domain.settling.active()
        && (prelude::advance(domain, env) || decision.write_free() && arrival::advance(domain, env))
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

    #[test]
    fn late_start_answers_do_not_advance_a_later_start() {
        for phase in [Reply::Account, Reply::Project, Reply::Uses, Reply::Adoption, Reply::Prelude] {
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
            match phase {
                Reply::Adoption => applied(&mut domain, token, None),
                Reply::Prelude => applied(
                    &mut domain,
                    token,
                    Some(forge::Answered::Work(forge::WorkOutcome::Started {
                        task: 3,
                        way: b"goal".as_slice().into(),
                        source: b"stock".as_slice().into(),
                        ignored: Box::new([]),
                    })),
                ),
                Reply::Account | Reply::Project | Reply::Uses => {
                    let env = Env { now: skein_lib::Time::ZERO, wall: skein_lib::Wall::EPOCH, limits };
                    let mut decision = Decision::decide(&mut domain.journal, &limits.journal);
                    reply(&mut domain, &env, &mut decision, token, people::Reply::Refused(people::Refusal::NotOffered));
                }
                Reply::Reset { .. } => unreachable!("start reply cases"),
            }
            assert_eq!(domain.playground_calls.start().expect("later start remains active").request, request);
            assert_eq!(domain.work.len(), before);
            assert!(!domain.playground_calls.awaiting(&token));
        }
    }
}
