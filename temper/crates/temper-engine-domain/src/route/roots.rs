//! Client and run batches outside a way (temper/docs/design/domain/ways/roots.md, 2–3).
use super::{Decision, Delegate, Domain, Env, Limits, work};
use alloc::boxed::Box;
use jig_domain_contract::{
    ops::{Act, Actor, Batch, Op, Proposed, party},
    requests::ApplicationScope,
};
use jig_domain_core_vocabulary::{people, tasks};
use skein_lib::{Decimal, bytes};
use temper_engine_domain_procedures::work_tools;
use temper_engine_domain_ways::work::{offers, tool_refusal_words};

pub(super) fn party(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    act: &Act,
) -> Option<people::Refusal> {
    let Actor::Party { sign_in, .. } = act.by else { return None };
    let project = match act.scope {
        ApplicationScope::Project(project) => project,
        ApplicationScope::Deployment => people::DEPLOYMENT,
        ApplicationScope::Own => return None,
    };
    for op in &act.ops {
        if let Op::Create { batch: Batch::People(batch) }
        | Op::Propose { proposed: Proposed::Batch(Batch::People(batch)), .. } = op
        {
            for (at, member) in batch.iter().enumerate() {
                if !party_work(domain, project, member) {
                    continue;
                }
                // Leave authentication and inaccessible projects to jig; do not disclose their catalogue.
                let frame = super::page_reads::frame(domain, env, decision, sign_in).ok()?;
                let visible = if project == people::DEPLOYMENT {
                    frame.deployment_role.is_some()
                } else {
                    super::kinds::member(domain, env, decision, &frame, project)
                };
                if !visible {
                    return None;
                }
                return Some(people::Refusal::Recipe { words: refusal(domain, project, at, b"", b"a root of work") });
            }
        }
    }
    None
}

fn party_work(domain: &Domain, project: u32, member: &party::Member) -> bool {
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
    is_work(executor, agent, domain, project, Parameters::Party(&member.parameters))
}

pub(super) fn run(domain: &Domain, caller: &tasks::RunContext, batch: &[Delegate], tool: &[u8]) -> Option<Box<[u8]>> {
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
        if is_work(member.executor, agent, domain, project, Parameters::Run(&member.spec.parameters)) {
            let prefix = bytes::concat(&[tool, b": "]);
            let words = refusal(domain, project, at, &prefix, b"work");
            return Some(if work_tools::role(caller) { role_refusal(caller, &words) } else { words });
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

fn is_work(executor: tasks::Executor, agent: Agent, domain: &Domain, project: u32, parameters: Parameters<'_>) -> bool {
    match executor {
        tasks::Executor::Procedure { .. } => true,
        tasks::Executor::Person(_) | tasks::Executor::Job { .. } => false,
        tasks::Executor::Agent { .. } => {
            !agent.exempt
                && (agent.tracked || agent.delegates || agent.symbols || holds_branch(domain, project, parameters))
        }
    }
}

fn holds_branch(domain: &Domain, project: u32, parameters: Parameters<'_>) -> bool {
    // The forge gives raw agents a branch holding on the writable home and on writable named repositories.
    if let Some(home) = domain.forge.home(project)
        && writable(home)
    {
        return true;
    }
    match parameters {
        Parameters::Party(parameters) => {
            for parameter in parameters {
                if let people::Parameter::Resource { connector, resource, .. } = parameter
                    && holds_repository(domain, project, *connector, *resource)
                {
                    return true;
                }
            }
        }
        Parameters::Run(parameters) => {
            for parameter in parameters {
                if let tasks::Parameter::Resource { connector, resource, .. } = parameter
                    && holds_repository(domain, project, *connector, *resource)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn holds_repository(domain: &Domain, project: u32, connector: u16, resource: u64) -> bool {
    if connector == domain.config.forge_connector
        && let Some(repository) = domain.forge.repository_tag(project, resource)
    {
        return writable(&repository);
    }
    false
}

fn writable(repository: &temper_engine_domain_forge::Repository) -> bool {
    repository.role != temper_engine_domain_forge::Role::Context && repository.kinds.push
}

fn refusal(domain: &Domain, project: u32, at: usize, prefix: &[u8], what: &[u8]) -> Box<[u8]> {
    let position = Decimal::of(u64::try_from(at).expect("bounded batch").saturating_add(1));
    let digits = Decimal::of(u64::from(project));
    let name = work::offers::project_name(domain, project, &digits);
    let ways = match work::catalog(domain, project) {
        Ok(catalog) => bytes::concat(&[name, b" offers ", &offers::start_names(&catalog)]),
        Err(why) => bytes::concat(&[name, b": ", &tool_refusal_words(why)]),
    };
    bytes::concat(&[prefix, b"task ", position.as_bytes(), b" would be ", what, b", which starts in a way; ", &ways])
}

fn role_refusal(caller: &tasks::RunContext, words: &[u8]) -> Box<[u8]> {
    let granted = match work_tools::role_grant(caller) {
        Ok(Some(grant)) => bytes::concat(&[b"granted ways: ", &offers::list_names(&grant.ways)]),
        Ok(None) => b"no grant; use the project's default way".as_slice().into(),
        Err(faults) => bytes::concat(&[b"the grant does not read: ", &work_tools::grant_fault(&faults)]),
    };
    bytes::concat(&[words, b"; a standing role starts work with start; ", &granted])
}
