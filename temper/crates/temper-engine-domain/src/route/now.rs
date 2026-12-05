//! The core's immediate outputs: payload reads, preparation and the door
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{Decision, Domain, Env, Limits, List, Request, forge, forge_route};
use crate::assemble::finish_brief_plan;
use alloc::boxed::Box;
use jig_domain_contract::parts;
use jig_domain_core::engine::{
    application::{Facts, Read},
    party,
};

fn workspace_facts_waiting(domain: &Domain, context: &parts::Preparation) -> bool {
    if domain.forge.workspace_reads_waiting() {
        return true;
    }
    match context.requester {
        jig_domain_contract::ops::Party::Task(parent) => domain.forge.producer_workspace_waiting(context.task, parent),
        jig_domain_contract::ops::Party::Person(_) | jig_domain_contract::ops::Party::Deployment { .. } => false,
    }
}

fn waiting_for_goal_workspace(domain: &Domain, context: &parts::Preparation) -> bool {
    if domain.forge.copy_waiting(context.task) {
        return true;
    }
    let Some(policy) = context.workspace_policy else { return false };
    !temper_engine_domain_procedures::workspace::workspace_disabled(policy)
        && domain.forge.goal_workspace_waiting(context.task, policy.modify)
}

pub(super) fn plan_brief(domain: &mut Domain, env: &Env<Limits>, context: Box<parts::Preparation>) {
    if waiting_for_goal_workspace(domain, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let workspace = forge_route::run_workspace(domain, env, &context);
    if workspace.is_none() && workspace_facts_waiting(domain, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let design = match &workspace {
        Some(workspace) if !workspace.run.designs.is_empty() => {
            let mut dot_goal = forge::DotGoal::Unrecorded;
            if let Some(home) = domain.forge.home(context.project) {
                for branch in &workspace.run.designs {
                    if branch.forge == home.provider.forge && branch.repository == home.provider.repository {
                        dot_goal = domain.forge.dot_goal(branch);
                        break;
                    }
                }
            }
            Some(dot_goal)
        }
        Some(_) | None => None,
    };
    let mut documents = None;
    let workspace = match workspace {
        Some(workspace) => {
            let items = &workspace.run.workspace;
            let directory = if items.documents.is_some() {
                Some(temper_engine_domain_procedures::workspace::documents::directory_index(&items.repositories))
            } else {
                None
            };
            let document_brief = if let Some(files) = &items.files {
                Some(forge::BriefSource::ChatFiles {
                    documents: directory,
                    received: files.received.clone(),
                    to_hand: files.to_hand.clone(),
                    hand: files.hand,
                })
            } else if let Some(item) = &items.documents {
                Some(forge::BriefSource::Documents {
                    directory: directory.expect("a documents directory is named"),
                    from: forge_route::documents::brief(&domain.forge, context.task, context.requester, item),
                })
            } else {
                None
            };
            match keep_workspace(domain, env, context.task, workspace) {
                Some(items) => {
                    documents = document_brief;
                    parts::Workspace::Items(items)
                }
                None => parts::Workspace::Unprepared,
            }
        }
        None => parts::Workspace::Unprepared,
    };
    let start = start_brief(domain, env, &context);
    finish_brief_plan(domain, env, &context, workspace, design, documents, start);
}

fn start_brief(domain: &mut Domain, env: &Env<Limits>, plan: &parts::Preparation) -> Option<forge::BriefSource> {
    let policy = plan.workspace_policy?;
    if policy.tools.0 & jig_domain_core::ToolFamilies::JIG.delegate.0 == 0 {
        return None;
    }
    let Facts::TaskContext(Some(task)) = super::application::facts(domain, env, Read::TaskContext { task: plan.task })
    else {
        return None;
    };
    temper_engine_domain_procedures::work_tools::start_brief(&task, policy.tools, domain.config.forge_connector)
}

fn keep_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut plan: forge_route::WorkspacePlan,
) -> Option<parts::Items> {
    let workspace = &mut plan.run;
    let mut holds = List::with_capacity(env.limits.tasks.holdings);
    for name in &workspace.names {
        holds.push(forge_route::hub_name(domain.config.forge_connector, name, &env.limits.tasks)?).ok()?;
    }
    let mut credentials = List::with_capacity(env.limits.forge.resources_per_task.saturating_add(1));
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
    let token = domain.fresh_part();
    let items = parts::Items {
        optional: ::core::mem::replace(&mut plan.optional_writes, Box::new([])),
        guide_limit: u32::try_from(workspace.workspace.repositories.len()).expect("bounded workspace"),
        token,
        size: workspace.size,
        writes: ::core::mem::replace(&mut workspace.writes, Box::new([])),
        holds: holds.into_boxed(),
        credentials: credentials.into_boxed(),
    };
    let inserted = domain.run_workspaces.insert((task, token), plan);
    assert!(inserted.expect("one part per live task").is_none(), "one workspace per token");
    Some(items)
}

fn keep_plan_wait(domain: &mut Domain, context: Box<parts::Preparation>) {
    assert!(
        domain.waiting_workspaces.insert(context.task, context).expect("one plan per live task").is_none(),
        "one outstanding plan per task"
    );
}

pub(super) fn abandon_brief(domain: &mut Domain, task: u64) {
    drop(domain.waiting_workspaces.remove(&task));
}

/// Retry only after the forge changes: a taking, its confirmation or a drift release.
pub(super) fn resume_workspaces(domain: &mut Domain, env: &Env<Limits>) {
    let mut ready = List::with_capacity(env.limits.tasks.tasks);
    for (&task, preparation) in &domain.waiting_workspaces {
        if !waiting_for_goal_workspace(domain, preparation) {
            ready.push(task).expect("waiting workspaces bounded by live tasks");
        }
    }
    for task in &ready {
        let context = domain.waiting_workspaces.remove(task).expect("collected preparation wait");
        plan_brief(domain, env, context);
    }
}

pub(crate) fn party_now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, output: party::Out) {
    match output {
        party::Out::SignInRefused { to } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::SignInRefused { to }));
        }
        party::Out::WatchRefused { watcher, why } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::WatchRefused { watcher, why }));
        }
        party::Out::RunText { watcher, turn, from, to, text, cut, call, writing, .. } => {
            let request =
                Request::Party(crate::PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing });
            let _sent = super::now(domain, request);
        }
        party::Out::CharterRoom { to, at, setting, failure } => {
            let reply = jig_domain_core_vocabulary::people::Reply::Refused(
                jig_domain_core_vocabulary::people::Refusal::Judged {
                    at,
                    setting,
                    why: crate::room::engine_words(failure),
                },
            );
            party_refused(domain, env, decision, to, reply);
        }
        party::Out::Reply { to, reply: reply @ jig_domain_core_vocabulary::people::Reply::Refused(_) } => {
            party_refused(domain, env, decision, to, reply);
        }
        party::Out::Reply { .. }
        | party::Out::Read { .. }
        | party::Out::Delivery { .. }
        | party::Out::WatchEnded { .. }
        | party::Out::Result { .. }
        | party::Out::NeedArrived { .. }
        | party::Out::CarriedUnused { .. }
        | party::Out::SourceSignedOut { .. }
        | party::Out::PublicRead { .. }
        | party::Out::ApplicationDelivery { .. }
        | party::Out::ApplicationWatchEnded { .. }
        | party::Out::Applied { .. } => unreachable!("held party output must not be immediate"),
    }
}

fn party_refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: skein_lib::ReplyTo,
    reply: jig_domain_core_vocabulary::people::Reply,
) {
    let token = to.into_token();
    if domain.playground_calls.awaiting(&token) {
        super::playground::reply(domain, env, decision, token, reply);
    } else {
        let to = skein_lib::ReplyTo::new(token);
        let request = Request::Party(crate::PartyRequest::Deliver(super::Delivery::WebReply { to, reply }));
        assert!(super::now(domain, request), "party refusal door reserved");
    }
}
