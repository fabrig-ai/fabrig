//! A run uses its work's recipes, or a standing role starts its command's default way
//! (temper/docs/design/domain/ways/README.md, 6 and 10).
use super::{Decision, Domain, Env, Limits, Refusal, Requester, Start, core, offers, people, tasks};
use crate::{RoleWork, route::forge_route::ChangeRefused};

use jig_domain_contract::requests::Caller;

use temper_engine_domain_ways::work::offers::{self as catalog_offers, Catalog};
use temper_protocol_temper_dir::Command;
use temper_protocol_ways::Grant;

pub(in crate::route) use temper_engine_domain_procedures::work_tools::{
    OUTSIDE, apply, ask_person, check_grant, creation, grant, member, outside, refused, role, task_member,
};
use temper_engine_domain_procedures::work_tools::{allowed, disallowed, role_refused};

pub(in crate::route) fn starts_way(domain: &Domain, project: u32, work: &RoleWork) -> bool {
    temper_engine_domain_procedures::work_tools::starts_way(&domain.forge, project, work)
}

pub(in crate::route) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    caller: &Caller,
    mut call: Start,
    spend: u64,
    grant: Option<&Grant>,
) -> Result<core::Delegate, ChangeRefused> {
    let member = prepare(domain, env, decision, caller, &mut call, grant)?;
    Ok(task_member(member, spend))
}

pub(in crate::route) fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    caller: &Caller,
    call: &mut Start,
    grant: Option<&Grant>,
) -> Result<core::Delegate, ChangeRefused> {
    let task = &caller.context;
    let requester = Requester::Task(task.task);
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
    if wanted.is_none()
        && let Catalog::Stock = catalog
    {
        return Err(ask_person(&[b"name a granted way to set its landing values in a stock project"]));
    }
    if let Some(name) = wanted.or(catalog_offers::default(&catalog, call.command))
        && !allowed(grant, name)
    {
        return Err(disallowed(grant, &catalog, name, call.command));
    }
    let (way, command) = match offers::select_role(domain, call.project, &catalog, wanted, call.command) {
        Ok(selected) => selected,
        Err(why) => return Err(role_refused(why)),
    };
    if !allowed(grant, &way.name) {
        return Err(disallowed(grant, &catalog, &way.name, call.command));
    }
    let selection = super::Selection {
        person,
        start: super::StartRecipe::Way(way),
        origin: catalog.origin(),
        grant,
        roster: Some(&caller.roster),
    };
    call.command = command;
    let requester = if command == Command::Milestone { Requester::Person(person) } else { requester };
    let values =
        super::Making { call, requester, offer: caller.creating_offer.as_deref(), caller: Some(&caller.delegation) };
    let member = match super::root_member(domain, env, decision, values, selection) {
        Ok(member) => member,
        Err(why) => return Err(role_refused(why)),
    };
    assert!(member.ignored.is_empty(), "role starts have no root agent LLM values");
    Ok(member.delegate)
}
