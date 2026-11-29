//! Adapt today's party input producers until they send acts (domain/contracts.md, 5).
use crate::routing::{Work, application_routes};
use crate::{Carried, Carrying, Core, Limits, Request, settings};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Act, Actor, Op, Proposed};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_people as people;
use skein_lib::{Env, Queue, Token};

pub(crate) fn ask(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    ask: people::Ask,
    models: Box<[Box<[u8]>]>,
) -> Queue<Request> {
    super::acts::start(core, env, work, Box::new(ask.into_act(by)), None, models)
}

pub(crate) fn key(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    ask: people::Ask,
    carried: Carried,
) -> Queue<Request> {
    super::acts::start(core, env, work, Box::new(ask.into_act(by)), Some(Carrying::Key(carried)), Box::new([]))
}

pub(crate) fn change_settings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    digest: [u8; 32],
    change: Box<settings::Change>,
) -> Queue<Request> {
    let op = Op::ChangeSettings {
        against: change.against,
        digest,
        projects: settings::application::projects(&change.items),
    };
    let act = Act::one(by, ApplicationScope::Deployment, op);
    super::acts::start(core, env, work, Box::new(act), Some(Carrying::Settings(change)), Box::new([]))
}

pub(crate) fn propose_settings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    digest: [u8; 32],
    change: Box<settings::Proposed>,
) -> Queue<Request> {
    let op = Op::Propose {
        proposed: Proposed::Settings { against: change.against, digest },
        reason: change.reason.clone(),
        as_holder: false,
    };
    let act = Act::one(by, ApplicationScope::Deployment, op);
    super::acts::start(core, env, work, Box::new(act), Some(Carrying::Proposed(change)), Box::new([]))
}

pub(crate) fn change_model(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    digest: [u8; 32],
    model: settings::catalogue::ModelAct,
) -> Queue<Request> {
    // The identity stays the same across settings revisions; the held change uses the current one.
    let act =
        Act::one(by, ApplicationScope::Deployment, Op::ChangeSettings { against: 0, digest, projects: Box::new([]) });
    super::acts::start(core, env, work, Box::new(act), Some(Carrying::Model(model)), Box::new([]))
}

pub(crate) fn application(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    by: Actor,
    scope: ApplicationScope,
    (connector, digest): (u16, [u8; 32]),
    (owner, carried): (Token, Option<Carried>),
) -> Queue<Request> {
    let act = Act::one(by, scope, Op::Application { connector, digest });
    super::acts::start(core, env, work, Box::new(act), Some(Carrying::Application { owner, carried }), Box::new([]))
}

pub(crate) fn application_part(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    request: Token,
    ask: people::Ask,
) -> Queue<Request> {
    // A part acts within the connector's existing flight, without a second client key or reply.
    application_routes::part(core, env, work, request, ask.into_intent())
}
