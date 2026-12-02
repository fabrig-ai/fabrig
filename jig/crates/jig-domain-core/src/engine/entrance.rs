//! The application's judgement before settings proposals, edits or a party's role act enter jig
//! (jig/docs/design/domain/engine/peers.md, 5.2).
use super::{Event, Peer, Request, application, host::Hosting, party};
use crate::{Carrying, Core, settings};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Actor, Op},
    requests::ApplicationScope,
    settings::Member,
};
use jig_domain_people::{Refusal, Reply};
use skein_lib::{List, Queue, ReplyTo, Token};

// There is only one entrance ask, answered before the engine advances any work.
const REPLY: Token = Token::new(0);

pub(super) fn party(core: &Core, input: &party::In) -> Option<application::JudgeEntrance> {
    let party::In::Act { act, carrying, .. } = input else { return None };
    let Actor::Party { .. } = act.by else { return None };
    if !core.config.application_judges_entrances() {
        return None;
    }
    let roles = match act.scope {
        ApplicationScope::Project(project) => roles(core, project, act.ops.as_slice()),
        ApplicationScope::Deployment | ApplicationScope::Own => None,
    };
    let items: Option<Box<[settings::Item]>> = match carrying {
        Some(Carrying::Settings(change)) => Some(change.items.clone()),
        Some(Carrying::Proposed(change)) => Some(change.items.clone()),
        Some(Carrying::Model(model @ settings::catalogue::ModelAct::Add { .. })) => {
            match settings::model_item(core, model.clone()) {
                Ok(item) => Some(Box::new([item])),
                Err(_) => None, // Jig answers malformed catalogue acts.
            }
        }
        Some(
            Carrying::Model(settings::catalogue::ModelAct::Picker { .. })
            | Carrying::Key(_)
            | Carrying::Application { .. },
        )
        | None => None,
    };
    let settings = match items {
        Some(items) => Some(Box::new(settings_facts(core, items))),
        None => None,
    };
    if roles.is_none() && settings.is_none() {
        return None;
    }
    Some(application::JudgeEntrance { reply: ReplyTo::new(REPLY), roles, settings })
}

/// The connector only sends a `Proposed` act for a whole proposal, after its approval check.
pub(super) fn run(
    core: &Core,
    act: &jig_domain_contract::ops::Act,
    carrying: Option<&Carrying>,
) -> Option<application::JudgeEntrance> {
    let Actor::Run { call, .. } = act.by else { return None };
    let Some(Carrying::Proposed(change)) = carrying else { return None };
    if !core.config.application_judges_entrances() || core.calls.decision(call).is_some() {
        return None;
    }
    Some(application::JudgeEntrance {
        reply: ReplyTo::new(REPLY),
        roles: None,
        settings: Some(Box::new(settings_facts(core, change.items.clone()))),
    })
}

fn settings_facts(core: &Core, items: Box<[settings::Item]>) -> application::SettingsEntrance {
    let current = core.settings.current();
    application::SettingsEntrance {
        items: settings::returns::complete(current, items),
        values: settings::preview::PreviewValues::from_current(current),
        names: core.projects.named_projects(),
    }
}

fn roles(core: &Core, project: u32, ops: &[Op]) -> Option<Box<application::RoleChange>> {
    let mut present = false;
    let mut proposed = List::uncapped();
    for op in ops {
        let Op::SetRoles { holdings } = op else { continue };
        present = true;
        for holding in holdings {
            let Some(kind) = core.people.kind(holding.person) else { continue };
            let identity = &core.people.identity(holding.person).expect("known party has an identity").key;
            proposed
                .push(Member { number: holding.person, kind, role: holding.role, identity: identity.clone() })
                .expect("uncapped candidates");
        }
    }
    if !present {
        return None;
    }
    Some(Box::new(application::RoleChange {
        roster: settings::facts::roster(core, project),
        proposed: proposed.into_boxed(),
    }))
}

pub(super) fn pause(core: &mut Core, input: Event, ask: application::JudgeEntrance, out: &mut Queue<Request>) {
    core.decision.pause_entrance(input);
    out.push(Request::AskApplication(Box::new(ask)));
}

pub(super) fn answered(
    core: &mut Core,
    reply: ReplyTo,
    verdict: application::ActVerdict,
    out: &mut Queue<Request>,
) -> Option<Event> {
    let input = core.decision.resume_entrance();
    assert!(reply.into_token() == REPLY, "the answer names the judged act");
    match (input, verdict) {
        (input, application::ActVerdict::Accept) => Some(input),
        (Event::Party(party::In::Act { act, carrying, .. }), verdict) => {
            let Actor::Party { reply: to, .. } = act.by else { unreachable!("a party's act") };
            let why = match verdict {
                application::ActVerdict::NotAPerson { party } => Refusal::NotAPerson { party },
                application::ActVerdict::Refused { at, setting, words } => {
                    let items: &[settings::Item] = match &carrying {
                        Some(Carrying::Settings(change)) => &change.items,
                        Some(Carrying::Proposed(change)) => &change.items,
                        Some(Carrying::Model(_) | Carrying::Key(_) | Carrying::Application { .. }) | None => &[],
                    };
                    let preview = settings::preview::Preview::new(core.settings.current());
                    let at = settings::returns::stock_position(preview, items, setting).unwrap_or(at);
                    Refusal::Judged { at, setting, why: words }
                }
                application::ActVerdict::Accept => unreachable!("accepted above"),
            };
            out.push(Request::Now(Peer::Party(party::Out::Reply { to, reply: Reply::Refused(why) })));
            None
        }
        (Event::Hosting(Hosting::Act { act, .. }), application::ActVerdict::Refused { words, .. }) => {
            let Actor::Run { reply: to, .. } = act.by else { unreachable!("a run's proposal") };
            out.push(Request::Now(Peer::Application(application::Out::RunSettingsRefused { to, words })));
            None
        }
        (Event::Hosting(_), application::ActVerdict::NotAPerson { .. }) => unreachable!("a run does not change roles"),
        (
            Event::Party(_)
            | Event::Hosting(_)
            | Event::Store(_)
            | Event::Account(_)
            | Event::Application(_)
            | Event::Resume(_)
            | Event::Host(..)
            | Event::Connector(..),
            _,
        ) => unreachable!("only acts are judged"),
    }
}
