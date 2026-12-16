//! A run uses its work's recipes, or a standing role starts one of its granted ways
//! (temper/docs/design/domain/ways/README.md, 6, and temper/docs/design/domain/ways/roles.md, 1).
use super::{Decision, Domain, Env, Limits, Refusal, Requester, Start, forge_route, members, offers, people, tasks};
use crate::route::core;
use crate::route::forge_route::ChangeRefused;
use temper_engine_domain_procedures::work_opening;

use jig_domain_contract::requests::Caller;

use temper_engine_domain_ways::work::offers::{
    self as catalog_offers, Origin, StartExecutor, start_executor, start_recipe,
};
use temper_protocol_temper_dir::Way;
use temper_protocol_ways::Grant;

use temper_engine_domain_procedures::work_tools::{allowed, disallowed, role_refused};
pub(in crate::route) use temper_engine_domain_procedures::work_tools::{
    apply, ask_person, check_grant, creation, grant, outside, refused, role, task_member,
};

pub(in crate::route) fn in_work(domain: &Domain, task: &tasks::RunContext) -> bool {
    domain.forge.copy(task.task).is_none() && temper_engine_domain_procedures::work_tools::work_recipes(task).is_some()
}

pub(in crate::route) fn outside_work(domain: &Domain, project: u32, tool: &[u8]) -> ChangeRefused {
    ChangeRefused::Words(temper_engine_domain_procedures::work_tools::outside_work(
        members::inputs(domain),
        project,
        tool,
    ))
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
    let source = match work_opening::source::select(members::inputs(domain), env, call, &way) {
        Ok(source) => source,
        Err(why) => return Err(role_refused(why)),
    };
    let selection =
        super::Selection { person, start: super::StartRecipe::Way(way), origin, grant, roster: Some(&caller.roster) };
    let values =
        super::Making { call, requester, offer: caller.creating_offer.as_deref(), caller: Some(&caller.delegation) };
    forge_route::project_charters::ensure(domain, env, decision, call.project, selection.origin.revision);
    let member = match work_opening::root_member(members::inputs(domain), env, values, &selection, source) {
        Ok(member) => member,
        Err(why) => return Err(role_refused(why)),
    };
    assert!(member.ignored.is_empty(), "role starts have no root agent LLM values");
    Ok(member.delegate)
}
