//! Identify raw batches that would start work outside a way (temper/docs/design/domain/ways/roots.md, 2–3).
use jig_domain_contract::{
    ops::{Act, Batch, Op, Proposed, party},
    procedures::Delegate,
};
use jig_domain_core_vocabulary::{people, tasks};
use temper_engine_domain_forge as forge;

/// The first work member's position within its party batch.
#[must_use]
pub fn party(forge: &forge::Domain, connector: u16, project: u32, act: &Act) -> Option<usize> {
    for op in &act.ops {
        if let Op::Create { batch: Batch::People(batch) }
        | Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), .. } = op
        {
            for (at, member) in batch.iter().enumerate() {
                if party_work(forge, connector, project, member) {
                    return Some(at);
                }
            }
        }
    }
    None
}

fn party_work(forge: &forge::Domain, connector: u16, project: u32, member: &party::Member) -> bool {
    let executor = match member.executor {
        party::TaskExecutor::Agent { charter } => tasks::Executor::Agent { charter },
        party::TaskExecutor::Procedure { connector, code } => tasks::Executor::Procedure { connector, code },
        party::TaskExecutor::Person(_) => return false,
    };
    let delegation = &member.authority.delegation;
    let agent = Agent {
        exempt: member.flags.conversation || member.flags.ended_by == party::EndedBy::Standing,
        tracked: member.tracked.is_some(),
        delegates: delegation.depth != 0 && delegation.tasks != 0 && !delegation.kinds.is_empty(),
        symbols: !member.symbols.is_empty(),
    };
    is_work(executor, agent, forge, connector, project, Parameters::Party(&member.parameters))
}

/// Find the first member that would start work outside the caller's way.
#[must_use]
pub fn run(forge: &forge::Domain, connector: u16, caller: &tasks::RunContext, batch: &[Delegate]) -> Option<usize> {
    if in_way(caller) {
        return None;
    }
    let project = caller.project;
    for (at, member) in batch.iter().enumerate() {
        let delegation = &member.authority.delegation;
        let agent = Agent {
            exempt: member.flags.conversation,
            tracked: member.tracked.is_some(),
            delegates: delegation.depth != 0 && delegation.tasks != 0 && !delegation.kinds.is_empty(),
            symbols: !member.symbolic_grants.is_empty(),
        };
        if is_work(member.executor, agent, forge, connector, project, Parameters::Run(&member.spec.parameters)) {
            return Some(at);
        }
    }
    None
}

fn in_way(caller: &tasks::RunContext) -> bool {
    let (Some(root), Some(_)) = (caller.work_root, &caller.recipes) else { return false };
    // StartChat keeps its own recipe for its charter, not a way's work recipes.
    if root == caller.task {
        return !caller.flags.conversation;
    }
    for ancestor in &caller.lineage {
        if ancestor.task == root {
            return !ancestor.flags.conversation;
        }
    }
    true
}

#[expect(clippy::struct_excessive_bools, reason = "independent facts of an agent batch member")]
struct Agent {
    exempt: bool,
    tracked: bool,
    delegates: bool,
    symbols: bool,
}

enum Parameters<'a> {
    Party(&'a [people::Parameter]),
    Run(&'a [tasks::Parameter]),
}

fn is_work(
    executor: tasks::Executor,
    agent: Agent,
    forge: &forge::Domain,
    connector: u16,
    project: u32,
    parameters: Parameters<'_>,
) -> bool {
    match executor {
        tasks::Executor::Procedure { .. } => true,
        tasks::Executor::Person(_) | tasks::Executor::Job { .. } => false,
        tasks::Executor::Agent { .. } => {
            !agent.exempt
                && (agent.tracked
                    || agent.delegates
                    || agent.symbols
                    || holds_branch(forge, connector, project, parameters))
        }
    }
}

fn holds_branch(forge: &forge::Domain, forge_connector: u16, project: u32, parameters: Parameters<'_>) -> bool {
    // The forge gives raw agents a branch holding on the writable home and on writable named repositories.
    if let Some(home) = forge.home(project)
        && writable(home)
    {
        return true;
    }
    match parameters {
        Parameters::Party(parameters) => {
            for parameter in parameters {
                if let people::Parameter::Resource { connector, resource, .. } = parameter
                    && holds_repository(forge, forge_connector, project, *connector, *resource)
                {
                    return true;
                }
            }
        }
        Parameters::Run(parameters) => {
            for parameter in parameters {
                if let tasks::Parameter::Resource { connector, resource, .. } = parameter
                    && holds_repository(forge, forge_connector, project, *connector, *resource)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn holds_repository(forge: &forge::Domain, forge_connector: u16, project: u32, connector: u16, resource: u64) -> bool {
    if connector == forge_connector
        && let Some(repository) = forge.repository_tag(project, resource)
    {
        return writable(&repository);
    }
    false
}

fn writable(repository: &forge::Repository) -> bool {
    repository.role != forge::Role::Context && repository.kinds.push
}
