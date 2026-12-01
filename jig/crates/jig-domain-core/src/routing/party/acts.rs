//! Party acts enter through the authority table, before any lookup (jig/docs/design/domain/operations.md, 3).
use crate::engine::{Peer, Request};
use crate::routing::{Work, application_routes, settings};
use crate::{Carrying, Core, Limits, Output};
use alloc::boxed::Box;
use jig_domain_contract::ops::{Act, Actor, Op, Proposed};
use jig_domain_contract::{self as contract, requests::ApplicationScope};
use jig_domain_people as people;
use skein_lib::{Env, Queue, ReplyTo};

pub(crate) fn start(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    act: Box<Act>,
    carrying: Option<Carrying>,
    models: Box<[Box<[u8]>]>,
) -> Queue<Output> {
    if core.application.key_conflicts(&core.people, env, &act, carrying.as_ref()) {
        return rejected(core, *act, carrying, people::Reply::Refused(people::Refusal::KeyConflict));
    }
    for (at, op) in act.ops.as_slice().iter().enumerate() {
        if !jig_domain_authority::offered(&act.by, op) {
            let why = people::Refusal::NotOffered;
            let reply = if act.compound {
                let at = u32::try_from(at).expect("bounded operation index");
                people::Reply::Outcome(people::Outcome::refused_at(Some(at), why))
            } else {
                people::Reply::Refused(why)
            };
            return rejected(core, *act, carrying, reply);
        }
    }
    if core.stopping() || (carrying.is_none() && !core.ready()) {
        return rejected(core, *act, carrying, people::Reply::Again(people::Again::NotReady));
    }
    let op = if let [op] = act.ops.as_slice()
        && !act.compound
    {
        Some(op)
    } else {
        None
    };
    match (carrying, op) {
        (None, _) => super::people::route_people(core, env, work, people::Event::Act { act, models }),
        (Some(Carrying::Key(carried)), Some(Op::AccountChange { .. })) => {
            super::key_routes::start(core, env, work, act, models, carried)
        }
        (Some(Carrying::Application { owner, carried, named_tasks }), Some(Op::Application { connector, .. })) => {
            if !crate::request_context::fits(&env.limits, &named_tasks) {
                return rejected(
                    core,
                    *act,
                    Some(Carrying::Application { owner, carried, named_tasks }),
                    people::Reply::Refused(people::Refusal::Limit { which: people::LimitKind::Inputs }),
                );
            }
            let input = application_routes::Input {
                connector: *connector,
                owner,
                sign_in: match act.by {
                    Actor::Party { sign_in, .. } => sign_in,
                    Actor::Deployment { .. } | Actor::Run { .. } | Actor::Procedure { .. } => {
                        unreachable!("party application input")
                    }
                },
                carried: application_routes::number(carried),
                named_tasks,
            };
            application_routes::start(core, env, work, act, models, input)
        }
        (Some(Carrying::Settings(change)), Some(Op::ChangeSettings { against, projects, .. }))
            if act.scope == ApplicationScope::Deployment
                && *against == change.against
                && *projects == crate::settings::application::projects(&change.items) =>
        {
            settings::dispatch::start(core, env, work, act, models, change)
        }
        (Some(Carrying::Model(model)), Some(Op::ChangeSettings { against: 0, projects, .. }))
            if act.scope == ApplicationScope::Deployment && projects.is_empty() =>
        {
            settings::dispatch::model_start(core, env, work, act, models, model)
        }
        (
            Some(Carrying::Proposed(change)),
            Some(Op::Propose { proposed: Proposed::Settings { against, .. }, reason, .. }),
        ) if act.scope == ApplicationScope::Deployment && *against == change.against && *reason == change.reason => {
            settings::dispatch::propose_start(core, env, work, act, models, *change)
        }
        (carrying @ Some(_), None) => rejected(
            core,
            *act,
            carrying,
            people::Reply::Refused(people::Refusal::Limit { which: people::LimitKind::Operations }),
        ),
        (carrying @ Some(_), Some(_)) => {
            rejected(core, *act, carrying, people::Reply::Refused(people::Refusal::NotOffered))
        }
    }
}

fn rejected(core: &Core, act: Act, carrying: Option<Carrying>, reply: people::Reply) -> Queue<Output> {
    let Actor::Party { reply: to, .. } = act.by else { unreachable!("party refusal") };
    let request = answer(to, reply);
    match carrying {
        Some(Carrying::Key(carried)) => application_routes::first(Some(carried.number), request),
        Some(Carrying::Application { owner, carried, .. }) => {
            let mut out = application_routes::first(application_routes::number(carried), request);
            for op in &act.ops {
                if let Op::Application { connector, .. } = op
                    && core.config.connectors().contains(connector)
                {
                    out.push(Output::Port(Request::Ask(
                        contract::Connector(*connector),
                        contract::Ask::Requests(contract::requests::Ask::Drop { owner }),
                    )));
                    break;
                }
            }
            out
        }
        Some(Carrying::Settings(_) | Carrying::Proposed(_) | Carrying::Model(_)) | None => request,
    }
}

fn answer(to: ReplyTo, reply: people::Reply) -> Queue<Output> {
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Held(Peer::Party(crate::engine::party::Out::Reply { to, reply }))));
    out
}
