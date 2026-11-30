//! A run uses its work's recipes, or a standing role starts its command's default way
//! (temper/docs/design/domain/ways/README.md, 6 and 10).
use super::{Decision, Domain, Env, Limits, Refusal, Requester, Start, core, offers, people, tasks};
use crate::{RoleWork, route::forge_route::ChangeRefused};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_ways::work::offers::{self as catalog_offers, Catalog};
use temper_protocol_temper_dir::Command;
use temper_protocol_ways::{Fault, Grant, GrantValue, read_grant};

pub(in crate::route) const OUTSIDE: &[u8] = b"recipe: this task has no work with a way";

pub(in crate::route) fn role(domain: &Domain, task: u64) -> bool {
    let Some(row) = domain.tasks().task(task) else { return false };
    row.flags.ended_by == tasks::EndedBy::Standing
}

/// Read the calling role's live words, never its run's opening brief or its delegates' words.
pub(in crate::route) fn role_grant(domain: &Domain, task: u64) -> Result<Option<Grant>, Box<[Fault]>> {
    let Some(row) = domain.tasks().task(task) else { return Ok(None) };
    if row.flags.ended_by != tasks::EndedBy::Standing {
        return Ok(None);
    }
    read_grant(&row.spec.words)
}

pub(in crate::route) fn grant(domain: &Domain, task: u64) -> Result<Option<Grant>, ChangeRefused> {
    match role_grant(domain, task) {
        Ok(grant) => Ok(grant),
        Err(faults) => Err(ask_person(&[&grant_fault(&faults)])),
    }
}

pub(super) fn grant_fault(faults: &[Fault]) -> Box<[u8]> {
    let fault = faults.first().expect("a grant reader error has a fault");
    let line = Decimal::of(u64::from(fault.line));
    bytes::concat(&[b"line ", line.as_bytes(), b": ", &fault.why])
}

/// An unnamed stock call keeps the legacy path; an unread home is not a stock catalog.
pub(in crate::route) fn starts_way(domain: &Domain, project: u32, work: &RoleWork) -> bool {
    if member(work).is_some() {
        return true;
    }
    let Some(home) = domain.forge.home(project) else { return false };
    let Some(row) = domain.forge.temper_revision(project) else { return true };
    row.home != home.provider
        || row.number == 0
        || row.commit.is_none()
        || offers::file(row, offers::WAYS_TOML).is_some()
}

pub(in crate::route) fn member(work: &RoleWork) -> Option<&'static [u8]> {
    if work.way.is_some() {
        Some(b"way")
    } else if work.ci.is_some() {
        Some(b"ci")
    } else if work.up_to_date.is_some() {
        Some(b"up_to_date")
    } else if work.approvals.is_some() {
        Some(b"approvals")
    } else {
        None
    }
}

pub(in crate::route) fn outside(work: &RoleWork) -> Result<(), ChangeRefused> {
    if let Some(name) = member(work) {
        return Err(ChangeRefused::Words(bytes::concat(&[
            name,
            b": a standing role starts a way with this member; a person starts one with temper ctl",
        ])));
    }
    Ok(())
}

pub(in crate::route) fn check_grant(
    grant: Option<&Grant>,
    work: &RoleWork,
    recipe: bool,
    change: Option<&crate::ChangeCall>,
) -> Result<(), ChangeRefused> {
    if work.way.is_some() && grant.is_none() {
        return Err(ask_person(&[b"way: this standing role has no grant"]));
    }
    for (present, value, name) in [
        (work.ci.is_some(), GrantValue::Ci, b"ci".as_slice()),
        (work.up_to_date.is_some(), GrantValue::UpToDate, b"up_to_date"),
        (work.approvals.is_some(), GrantValue::Approvals, b"approvals"),
    ] {
        if present {
            check_value(grant, value, name)?;
        }
    }
    if let Some(change) = change {
        if change.producer.is_some() {
            check_value(grant, GrantValue::Producer, b"producer")?;
        }
        if change.llm_present || change.llm != crate::ChangeLlm::default() {
            check_value(grant, GrantValue::Llm, b"llm")?;
        }
        if change.questions.is_some() {
            check_value(grant, GrantValue::Questions, b"questions")?;
        }
    }
    if recipe {
        return Err(ask_person(&[b"recipe: a standing role is in no work; omit recipe and use way"]));
    }
    Ok(())
}

fn check_value(grant: Option<&Grant>, value: GrantValue, name: &[u8]) -> Result<(), ChangeRefused> {
    if let Some(grant) = grant
        && grant.gives(value).is_some()
    {
        return Ok(());
    }
    Err(ask_person(&[name, b": the grant does not give this value"]))
}

fn allowed(grant: Option<&Grant>, name: &[u8]) -> bool {
    let Some(grant) = grant else { return true };
    for granted in &grant.ways {
        if granted.as_ref() == name {
            return true;
        }
    }
    false
}

fn disallowed(grant: Option<&Grant>, catalog: &Catalog<'_>, name: &[u8], command: Command) -> ChangeRefused {
    let grant = grant.expect("only a grant can exclude a way");
    let names = catalog_offers::fitting(catalog, &grant.ways, command);
    let mut fitting: List<&[u8]> = List::with_capacity(32);
    for name in names {
        if !fitting.is_empty() {
            fitting.push(b", ").expect("one separator per fitting way");
        }
        fitting.push(name).expect("the grant bounds the fitting ways");
    }
    if fitting.is_empty() {
        fitting.push(b"none").expect("one empty list label");
    }
    ask_person(&[
        b"way `",
        name,
        b"` is not in the grant; granted ways for `",
        command.name(),
        b"`: ",
        &bytes::concat(fitting.as_slice()),
    ])
}

pub(in crate::route) fn ask_person(parts: &[&[u8]]) -> ChangeRefused {
    ChangeRefused::Words(bytes::concat(&[
        &bytes::concat(parts),
        b"; the standing role asks its person to decide or start the work",
    ]))
}

pub(in crate::route) use temper_engine_domain_ways::work::creation;

pub(in crate::route) fn apply(call: &mut Start, work: &RoleWork) {
    call.way.clone_from(&work.way);
    call.values.ci = work.ci;
    call.values.up_to_date = work.up_to_date;
    call.values.approvals.clone_from(&work.approvals);
}

pub(in crate::route) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    mut call: Start,
    spend: u64,
    grant: Option<&Grant>,
) -> Result<core::Delegate, ChangeRefused> {
    let member = prepare(domain, env, decision, task, &mut call, grant)?;
    Ok(task_member(member, spend))
}

pub(in crate::route) fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    task: u64,
    call: &mut Start,
    grant: Option<&Grant>,
) -> Result<core::Delegate, ChangeRefused> {
    let requester = Requester::Task(task);
    let person = match super::person(domain, call.project, requester) {
        Ok(person) => person,
        Err(why) => return Err(role_refused(why)),
    };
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
    let selection = super::Selection { person, start: super::StartRecipe::Way(way), origin: catalog.origin(), grant };
    call.command = command;
    let requester = if command == Command::Milestone { Requester::Person(person) } else { requester };
    let member = match super::root_member(domain, env, decision, requester, call, selection) {
        Ok(member) => member,
        Err(why) => return Err(role_refused(why)),
    };
    assert!(member.ignored.is_empty(), "role starts have no root agent LLM values");
    Ok(member.delegate)
}

pub(in crate::route) fn task_member(mut delegate: core::Delegate, spend: u64) -> core::Delegate {
    // A given budget uses the tool's ordinary allocation, not a way value
    // chosen by the role. A recipe's own amount is left to jig's admission.
    if let people::Budget::AsAllowed { cap } = delegate.budget {
        delegate.authority.budget.spend = spend.min(cap.unwrap_or(u64::MAX));
        delegate.budget = people::Budget::Named;
    }
    delegate
}

fn role_refused(why: Refusal) -> ChangeRefused {
    ask_person(&[&temper_engine_domain_ways::work::tool_refusal_words(why)])
}

pub(in crate::route) fn refused(why: Refusal) -> ChangeRefused {
    ChangeRefused::Words(temper_engine_domain_ways::work::tool_refusal_words(why))
}

pub(in crate::route) fn charter_number(
    domain: &Domain,
    project: u32,
    revision: u64,
    reference: &tasks::CharterRef,
) -> Option<u32> {
    let core = domain.engine.core();
    let settings = super::members::settings(core, project, revision, reference)?;
    core.charter_named(settings)
}
