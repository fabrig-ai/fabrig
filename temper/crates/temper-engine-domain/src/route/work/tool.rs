//! A run uses its work's recipes, or a standing role starts one of its granted ways
//! (temper/docs/design/domain/ways/README.md, 6 and 10).
use super::{Decision, Domain, Env, Limits, Refusal, Requester, Start, core, offers, people, tasks};
use crate::{RoleWork, route::forge_route::ChangeRefused};

use jig_domain_contract::requests::Caller;

use temper_engine_domain_ways::work::offers::{
    self as catalog_offers, Origin, StartExecutor, start_executor, start_recipe,
};
use temper_protocol_temper_dir::Way;
use temper_protocol_ways::Grant;

pub(in crate::route) use temper_engine_domain_procedures::work_tools::{
    OUTSIDE, apply, ask_person, check_grant, creation, grant, member, outside, refused, role, task_member,
};
use temper_engine_domain_procedures::work_tools::{allowed, disallowed, role_refused};

pub(in crate::route) fn starts_way(domain: &Domain, project: u32, work: &RoleWork) -> bool {
    temper_engine_domain_procedures::work_tools::starts_way(&domain.forge, project, work)
}

pub(in crate::route) struct Selected {
    person: u64,
    way: Way,
    origin: Origin,
}

impl Selected {
    pub(in crate::route) fn way(&self) -> &Way {
        &self.way
    }
}

pub(in crate::route) fn select(
    domain: &Domain,
    caller: &Caller,
    call: &Start,
    grant: Option<&Grant>,
) -> Result<Selected, ChangeRefused> {
    let task = &caller.context;
    let tasks::Party::Person(person) = task.requester else {
        return Err(role_refused(super::words(b"the task has no person requester")));
    };
    if task.project != call.project {
        return Err(role_refused(Refusal::Core(people::Refusal::Unknown)));
    }
    let catalog = match offers::catalog(domain, call.project) {
        Ok(catalog) => catalog,
        Err(why) => return Err(role_refused(why)),
    };
    let wanted = call.way.as_deref();
    let way = if let Some(name) = wanted {
        if !allowed(grant, name) {
            return Err(disallowed(grant, name));
        }
        offers::named(domain, call.project, &catalog, name)
    } else if let Some(grant) = grant {
        match catalog_offers::granted(&catalog, &grant.ways) {
            Ok(Some(way)) => Ok(way),
            Ok(None) => return Err(ask_person(&[b"none of the granted ways is offered for a start"])),
            Err(why) => Err(why),
        }
    } else {
        offers::select(domain, call.project, &catalog, None)
    };
    match way {
        Ok(way) => Ok(Selected { person, way, origin: catalog.origin() }),
        Err(why) => Err(role_refused(why)),
    }
}

pub(in crate::route) fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    caller: &Caller,
    call: &Start,
    grant: Option<&Grant>,
    selected: Selected,
) -> Result<core::Delegate, ChangeRefused> {
    let Selected { person, way, origin } = selected;
    let requester = if start_executor(start_recipe(&way)) == StartExecutor::Gathering {
        Requester::Person(person)
    } else {
        Requester::Task(caller.context.task)
    };
    let selection =
        super::Selection { person, start: super::StartRecipe::Way(way), origin, grant, roster: Some(&caller.roster) };
    let values =
        super::Making { call, requester, offer: caller.creating_offer.as_deref(), caller: Some(&caller.delegation) };
    let member = match super::root_member(domain, env, decision, values, selection) {
        Ok(member) => member,
        Err(why) => return Err(role_refused(why)),
    };
    assert!(member.ignored.is_empty(), "role starts have no root agent LLM values");
    Ok(member.delegate)
}
