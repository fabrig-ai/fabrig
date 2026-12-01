//! Work tool flags, standing-role grants and the admitted delegate choice.
use crate::change::ChangeRefused;
use alloc::boxed::Box;
use jig_domain_core as core;
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, List, bytes};
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm, RoleWork, StartWork as Start};
use temper_engine_domain_forge as forge;
use temper_engine_domain_ways::work::{
    Refusal,
    offers::{self, Catalog},
};
use temper_protocol_temper_dir::Command;
use temper_protocol_ways::{Fault, Grant, GrantValue, read_grant};
pub const OUTSIDE: &[u8] = b"recipe: this task has no work with a way";

#[must_use]
pub fn role(task: &tasks::RunContext) -> bool {
    task.ended_by == tasks::EndedBy::Standing
}

/// Read the calling role's live words, never its run's opening brief or its delegates' words.
pub fn role_grant(task: &tasks::RunContext) -> Result<Option<Grant>, Box<[Fault]>> {
    if !role(task) {
        return Ok(None);
    }
    read_grant(&task.spec.words)
}

pub fn grant(task: &tasks::RunContext) -> Result<Option<Grant>, ChangeRefused> {
    match role_grant(task) {
        Ok(grant) => Ok(grant),
        Err(faults) => Err(ask_person(&[&grant_fault(&faults)])),
    }
}

#[must_use]
pub fn grant_fault(faults: &[Fault]) -> Box<[u8]> {
    let fault = faults.first().expect("a grant reader error has a fault");
    let line = Decimal::of(u64::from(fault.line));
    bytes::concat(&[b"line ", line.as_bytes(), b": ", &fault.why])
}

/// An unnamed stock call keeps the legacy path; an unread home is not a stock catalog.
#[must_use]
pub fn starts_way(forge: &forge::Domain, project: u32, work: &RoleWork) -> bool {
    if member(work).is_some() {
        return true;
    }
    let Some(home) = forge.home(project) else { return false };
    let Some(row) = forge.temper_revision(project) else { return true };
    row.home != home.provider
        || row.number == 0
        || row.commit.is_none()
        || offers::file(row, offers::WAYS_TOML).is_some()
}

#[must_use]
pub fn member(work: &RoleWork) -> Option<&'static [u8]> {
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

pub fn outside(work: &RoleWork) -> Result<(), ChangeRefused> {
    if let Some(name) = member(work) {
        return Err(ChangeRefused::Words(bytes::concat(&[
            name,
            b": a standing role starts a way with this member; a person starts one with temper ctl",
        ])));
    }
    Ok(())
}

pub fn check_grant(
    grant: Option<&Grant>,
    work: &RoleWork,
    recipe: bool,
    change: Option<&ChangeCall>,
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
        if change.llm_present || change.llm != ChangeLlm::default() {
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

#[must_use]
pub fn allowed(grant: Option<&Grant>, name: &[u8]) -> bool {
    let Some(grant) = grant else { return true };
    for granted in &grant.ways {
        if granted.as_ref() == name {
            return true;
        }
    }
    false
}

#[must_use]
pub fn disallowed(grant: Option<&Grant>, catalog: &Catalog<'_>, name: &[u8], command: Command) -> ChangeRefused {
    let grant = grant.expect("only a grant can exclude a way");
    let names = offers::fitting(catalog, &grant.ways, command);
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

#[must_use]
pub fn ask_person(parts: &[&[u8]]) -> ChangeRefused {
    ChangeRefused::Words(bytes::concat(&[
        &bytes::concat(parts),
        b"; the standing role asks its person to decide or start the work",
    ]))
}

pub use temper_engine_domain_ways::work::creation;

pub fn apply(call: &mut Start, work: &RoleWork) {
    call.way.clone_from(&work.way);
    call.values.ci = work.ci;
    call.values.up_to_date = work.up_to_date;
    call.values.approvals.clone_from(&work.approvals);
}

#[must_use]
pub fn task_member(mut delegate: core::Delegate, spend: u64) -> core::Delegate {
    // A given budget uses the tool's ordinary allocation, not a way value
    // chosen by the role. A recipe's own amount is left to jig's admission.
    if let people::Budget::AsAllowed { cap } = delegate.budget {
        delegate.authority.budget.spend = spend.min(cap.unwrap_or(u64::MAX));
        delegate.budget = people::Budget::Named;
    }
    delegate
}

#[must_use]
pub fn role_refused(why: Refusal) -> ChangeRefused {
    ask_person(&[&temper_engine_domain_ways::work::tool_refusal_words(why)])
}

#[must_use]
pub fn refused(why: Refusal) -> ChangeRefused {
    ChangeRefused::Words(temper_engine_domain_ways::work::tool_refusal_words(why))
}
