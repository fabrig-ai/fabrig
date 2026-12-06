//! Plan a run's checkout parts and chat files for the host (domain/root-translation.md, 2.1).
use super::WorkspacePlan;
use alloc::boxed::Box;
use jig_domain_contract::{ops::Party, parts};
use skein_lib::{Env, List, Queue};
use temper_engine_domain_boundary::{ForgeWorkspace, routing::PartNames};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_translate::{hub_name, workspaces::documents};

#[must_use]
pub fn workspace_facts_waiting(forge: &forge::Domain, context: &parts::Preparation) -> bool {
    if forge.workspace_reads_waiting() {
        return true;
    }
    match context.requester {
        Party::Task(parent) => forge.producer_workspace_waiting(context.task, parent),
        Party::Person(_) | Party::Deployment { .. } => false,
    }
}

#[must_use]
pub fn waiting_for_goal_workspace(forge: &forge::Domain, context: &parts::Preparation) -> bool {
    if forge.copy_waiting(context.task) {
        return true;
    }
    let Some(policy) = context.workspace_policy else { return false };
    !super::workspace_disabled(policy) && forge.goal_workspace_waiting(context.task, policy.modify)
}

#[must_use]
pub fn design(forge: &forge::Domain, project: u32, workspace: Option<&WorkspacePlan>) -> Option<forge::DotGoal> {
    match workspace {
        Some(workspace) if !workspace.run.designs.is_empty() => {
            let mut dot_goal = forge::DotGoal::Unrecorded;
            if let Some(home) = forge.home(project) {
                for branch in &workspace.run.designs {
                    if branch.forge == home.provider.forge && branch.repository == home.provider.repository {
                        dot_goal = forge.dot_goal(branch);
                        break;
                    }
                }
            }
            Some(dot_goal)
        }
        Some(_) | None => None,
    }
}

#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the optional documents item without a closure")]
pub fn brief(
    forge: &forge::Domain,
    context: &parts::Preparation,
    items: &ForgeWorkspace,
) -> Option<forge::BriefSource> {
    let directory =
        if items.documents.is_some() { Some(super::documents::directory_index(&items.repositories)) } else { None };
    if let Some(files) = &items.files {
        Some(forge::BriefSource::ChatFiles {
            documents: directory,
            received: files.received.clone(),
            to_hand: files.to_hand.clone(),
            hand: files.hand,
        })
    } else {
        match &items.documents {
            Some(item) => Some(forge::BriefSource::Documents {
                directory: directory.expect("a documents directory is named"),
                from: documents::brief(forge, context.task, context.requester, item),
            }),
            None => None,
        }
    }
}

/// Bind a name only once every hold and credential fits.
#[must_use]
pub fn prepare(
    plan: &mut WorkspacePlan,
    limits: &Limits,
    connector: u16,
    names: &mut PartNames,
) -> Option<parts::Items> {
    let workspace = &mut plan.run;
    let mut holds = List::with_capacity(limits.tasks.holdings);
    for name in &workspace.names {
        holds.push(hub_name(connector, name, &limits.tasks)?).ok()?;
    }
    let mut credentials = List::with_capacity(limits.forge.resources_per_task.saturating_add(1));
    for repository in &workspace.workspace.repositories {
        if !credentials.as_slice().contains(&repository.identity) {
            credentials.push(repository.identity).expect("one identity per repository");
        }
    }
    if let Some(documents) = &workspace.workspace.documents
        && !credentials.as_slice().contains(&documents.identity)
    {
        credentials.push(documents.identity).expect("one extra identity for documents");
    }
    let token = names.fresh();
    Some(parts::Items {
        optional: ::core::mem::replace(&mut plan.optional_writes, Box::new([])),
        guide_limit: u32::try_from(workspace.workspace.repositories.len()).expect("bounded workspace"),
        token,
        size: workspace.size,
        writes: ::core::mem::replace(&mut workspace.writes, Box::new([])),
        holds: holds.into_boxed(),
        credentials: credentials.into_boxed(),
    })
}

/// Return a settled answer if there are no names to claim. Otherwise the root judges the forge's outputs.
#[must_use]
pub fn take_claim(
    forge: &mut forge::Domain,
    env: &Env<Limits>,
    forge_env: &Env<forge::Limits>,
    task: u64,
    plan: &mut WorkspacePlan,
    optional: &[bool],
    out: &mut Queue<forge::Request>,
) -> Option<bool> {
    if plan.select_pushes(env.limits.forge.resources_per_task, optional).is_none() {
        return Some(false);
    }
    let workspace = &plan.run;
    if workspace.names.is_empty() && workspace.designs.is_empty() {
        return Some(true);
    }
    let Some(resources) = crate::effects::claim_names(forge, &env.limits, task, &workspace.names, &workspace.designs)
    else {
        return Some(false);
    };
    let own_holds = workspace.own_holds.clone();
    forge::step(forge, forge_env, forge::Event::Names { task, resources }, out);
    for resource in own_holds {
        forge::step(forge, forge_env, forge::Event::Hold { entry: 0, task, resource, from: None }, out);
    }
    None
}

/// The claim precedes the copy assignment in the same decision.
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches the optional copy turn without a closure")]
pub fn claimed(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    attempt: u64,
    workspace: &ForgeWorkspace,
) -> [Option<forge::Event>; 2] {
    let (writes, designs, holders) = super::claimed_writes(forge, connector, env, task, workspace)
        .expect("the claim retains its bounded forge writes");
    let mut copy_turn = None;
    for repository in &workspace.repositories {
        if let Some(copy) = &repository.copy {
            copy_turn = Some(forge::CopyTurn { attempt, start: copy.due });
            break;
        }
    }
    let files = crate::workspace_claims::file_numbers(workspace);
    let names = if writes.is_empty() && designs.is_empty() {
        None
    } else {
        Some(forge::Event::Claim { task, attempt, writes, designs, holders })
    };
    let copy = match copy_turn {
        Some(turn) => Some(forge::Event::CopyAssigned { task, turn, files }),
        None => None,
    };
    [names, copy]
}
