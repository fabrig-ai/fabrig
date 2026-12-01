//! Standing-role batches and amendments before root admission.
use crate::work_tools;
use alloc::boxed::Box;
use jig_domain_contract::procedures::Delegate;
use jig_domain_core_vocabulary::tasks;
use skein_lib::bytes;
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_domain_ways::work::offers;
use temper_protocol_ways::GrantValue;
#[must_use]
pub fn batch(
    forge: &forge::Domain,
    connector_number: u16,
    task: &tasks::RunContext,
    members: &[Delegate],
) -> Option<&'static [u8]> {
    if !work_tools::role(task) {
        return None;
    }
    let project = task.project;
    let home = forge.home(project)?;
    let revision = forge.temper_revision(project)?;
    if revision.home != home.provider || offers::file(revision, offers::WAYS_TOML).is_none() {
        return None;
    }
    for member in members {
        if let tasks::Executor::Procedure { connector, code: CHANGE_CODE } = member.executor
            && connector == connector_number
        {
            return Some(b"a standing role makes work with change and goal, not the raw forge change procedure");
        }
        if let tasks::Executor::Agent { .. } = member.executor
            && !leaf(member, home)
        {
            return Some(b"a standing role makes work with change and goal; a raw agent must be an untracked leaf without delegation, named resources or holdings");
        }
    }
    None
}

fn leaf(member: &Delegate, home: &forge::Repository) -> bool {
    let delegation = &member.authority.delegation;
    if (delegation.depth != 0 && delegation.tasks != 0 && !delegation.kinds.is_empty())
        || member.tracked.is_some()
        || !member.symbolic_grants.is_empty()
    {
        return false;
    }
    for parameter in &member.spec.parameters {
        if let tasks::Parameter::Resource { .. } = parameter {
            return false;
        }
    }
    // A raw agent below a role would also take the home repository's implicit branch holding.
    home.role == forge::Role::Context || !home.kinds.push
}

#[must_use]
pub fn amendment(
    role: &tasks::RunContext,
    target: Option<&tasks::RunContext>,
    edit: &tasks::Amendment,
) -> Option<Box<[u8]>> {
    if !work_tools::role(role) {
        return None;
    }
    let row = target?;
    // Leave access to unrelated tasks for jig to decide, without inspecting their work's values.
    if !in_subtree(row, role.task) || row.recipes.is_none() {
        return None;
    }
    let priority = match edit.tracked {
        Some(tasks::Tracking::Tracked { priority }) => row.tracked != Some(priority),
        Some(tasks::Tracking::Untracked) => row.tracked.is_some(),
        None => false,
    };
    let deadline = if let Some(authority) = &edit.authority {
        authority.budget.deadline != row.authority.budget.deadline
    } else {
        false
    };
    let llm = edit.llm.is_some();
    if !llm && !priority && !deadline {
        return None;
    }
    let grant = match work_tools::role_grant(role) {
        Ok(grant) => grant,
        Err(faults) => return Some(work_tools::grant_fault(&faults)),
    };
    for (sets, value, name) in [
        (llm, GrantValue::Llm, b"llm".as_slice()),
        (priority, GrantValue::Priority, b"priority"),
        (deadline, GrantValue::Deadline, b"deadline"),
    ] {
        if !sets {
            continue;
        }
        if let Some(grant) = &grant
            && grant.gives(value).is_some()
        {
            continue;
        }
        return Some(bytes::concat(&[
            name,
            b": the standing role's grant does not give this value; its person may set it or accept it proposed",
        ]));
    }
    None
}

fn in_subtree(row: &tasks::RunContext, root: u64) -> bool {
    if row.task == root {
        return true;
    }
    for ancestor in &row.lineage {
        if ancestor.task == root {
            return true;
        }
    }
    false
}
