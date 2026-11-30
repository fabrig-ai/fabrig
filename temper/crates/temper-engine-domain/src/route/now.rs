//! The core's immediate outputs: payload reads, preparation and the door
//! (jig's `domain/root.md`, 4; `testing/jig-test-domain/src/routes.rs`).
use super::{CallAnswer, Decision, Domain, Env, Limits, List, Request, forge, forge_route, relay_call};
use crate::assemble::finish_brief_plan;
use alloc::boxed::Box;
use jig_domain_brief as brief;
use jig_domain_contract::parts;
use jig_domain_core as core;
use jig_domain_tasks as tasks;

pub(crate) fn now(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, now: core::Now) {
    match now {
        core::Now::RequestRefused { request, problem } => {
            let _follow = forge_route::follow_make_refused(domain, request.raw(), problem.why);
            forge_route::way_catch_up::make_refused(domain, env, request.raw(), &problem);
        }
        core::Now::Host(_) | core::Now::PartBusy { .. } => unreachable!("host continuations belong to the engine"),
        core::Now::SettledCallRefused { to, tool, .. } => {
            super::host_route::refused(&env.limits, decision, to, tool);
        }
        core::Now::SignInRefused { to } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::SignInRefused { to }));
        }
        core::Now::WatchRefused { watcher, why } => {
            let _sent = super::now(domain, Request::Party(crate::PartyRequest::WatchRefused { watcher, why }));
        }
        core::Now::RunText { watcher, turn, from, to, text, cut, call, writing } => {
            let request =
                Request::Party(crate::PartyRequest::RunText { watcher, turn, from, to, text, cut, call, writing });
            let _sent = super::now(domain, request);
        }
        core::Now::BriefFailed { task, failure } => {
            let counts = match failure.fate {
                brief::GatherFate::Capacity => "capacity",
                brief::GatherFate::Transient => "transient",
                brief::GatherFate::Infrastructure => "infrastructure",
                brief::GatherFate::Permanent => "permanent",
            };
            super::diagnostics::emit(domain, crate::Fact::BriefFailed { task, counts, reason: failure.reason() });
        }
        core::Now::DropAssignment { task } => {
            drop(domain.job_workspaces.remove(&task));
            if let Some(parts) = domain.assignment_parts.remove(&task) {
                let section_bytes = crate::budget::section_bytes(&parts.sections);
                domain.release_bytes(section_bytes, "dropped assignment sections were held");
                domain.release_bytes(parts.transcript_bytes, "dropped assignment transcript was held");
            }
        }
        core::Now::Read { to, key, kind, answer } => {
            let to = super::host_route::bind_jig(domain, to, key);
            match kind {
                core::reads::RunReadKind::RelatedTaskText => {
                    let core::reads::Answer::RelatedTaskText(answer) = *answer else {
                        unreachable!("related task read")
                    };
                    super::host_route::read(domain, to, CallAnswer::TaskRead(answer));
                }
                core::reads::RunReadKind::Proposal => {
                    let answer = core::ProposalRead::from_read(*answer).expect("settings proposal answer");
                    super::see::proposal::answered(domain, to, Box::new(answer));
                }
                core::reads::RunReadKind::Settings => {
                    let answer = core::SettingsAnswer::from_read(*answer).expect("settings answer");
                    super::host_route::settings(domain, to, Box::new(answer));
                }
                core::reads::RunReadKind::Requester => super::see::person::answered(domain, to, *answer),
            }
        }
        core::Now::EffectAnswer { to, key, part } => {
            let to = super::host_route::bind_jig(domain, to, key);
            let answer = CallAnswer::from_core(&part).expect("effect wait answer");
            relay_call(domain, &env.limits, decision, to, answer);
        }
        core::Now::NoteBusy { to, key } => {
            let to = super::host_route::bind_jig(domain, to, key);
            relay_call(domain, &env.limits, decision, to, CallAnswer::NoteRefused(jig_domain_notes::Refusal::Busy));
        }
        core::Now::RecipesMoved { root, result } => super::work::moved(domain, env, decision, root, result),
        core::Now::ProjectChartersRefused { project, revision, fault } => {
            super::diagnostics::emit(
                domain,
                crate::Fact::ProjectCharters(crate::ProjectChartersDiagnostic {
                    project,
                    revision,
                    fault: crate::ProjectChartersFault::Refused(fault),
                }),
            );
        }
        core::Now::RestoreRefused => {
            unreachable!("the engine port reports start refusals with their failure");
        }
        core::Now::Account(request) => {
            assert!(super::now(domain, Request::Account(request)), "admitted account output fits the door");
        }
        core::Now::NotesIndexed { owner, lines, more } => {
            forge_route::status_route::notes_indexed(domain, env, owner, lines, more);
        }
        core::Now::NotesRecalled { owner, entries, more: _ } => {
            forge_route::status_route::notes_recalled(domain, env, owner, entries);
        }
        core::Now::NotesRefused { owner, why: _ } => {
            forge_route::status_route::notes_refused(domain, env, owner);
        }
    }
}

fn workspace_facts_waiting(domain: &Domain, context: &tasks::RunContext) -> bool {
    if domain.forge.workspace_reads_waiting() {
        return true;
    }
    match context.requester {
        tasks::Party::Task(parent) => domain.forge.producer_workspace_waiting(context.task, parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => false,
    }
}

fn waiting_for_goal_workspace(domain: &Domain, context: &parts::Preparation) -> bool {
    if domain.forge.copy_waiting(context.task) {
        return true;
    }
    let charter = match context.executor {
        tasks::Executor::Agent { charter } => charter,
        tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => return false,
    };
    let Some(charter) = domain.engine.core().charter(charter) else { return false };
    !crate::no_workspace(&charter.policy) && domain.forge.goal_workspace_waiting(context.task, charter.policy.modify)
}

pub(super) fn plan_brief(domain: &mut Domain, env: &Env<Limits>, context: Box<parts::Preparation>) {
    if waiting_for_goal_workspace(domain, &context) {
        keep_plan_wait(domain, context);
        return;
    }
    let workspace = if let Some(mut run) = domain.engine.core().tasks.run_context(context.task) {
        run.project = context.project;
        run.requester = context.requester;
        run.saved.clone_from(&context.saved);
        run.spec.clone_from(&context.spec);
        run.executor = context.executor;
        let workspace = forge_route::run_workspace(domain, env, &run, context.root);
        if workspace.is_none() && workspace_facts_waiting(domain, &run) {
            keep_plan_wait(domain, context);
            return;
        }
        workspace
    } else {
        None
    };
    let design = match &workspace {
        Some(workspace) if !workspace.designs.is_empty() => {
            let mut dot_goal = forge::DotGoal::Unrecorded;
            if let Some(home) = domain.forge.home(context.project) {
                for branch in &workspace.designs {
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
            let document_brief = if let Some(item) = &workspace.workspace.documents {
                Some((
                    forge_route::documents::directory_index(&workspace.workspace.repositories),
                    if item.writable {
                        None
                    } else {
                        match item.start {
                            Some(commit) => Some(forge::BriefCommit(commit)),
                            None => None,
                        }
                    },
                ))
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
    finish_brief_plan(domain, env, &context, workspace, design, documents);
}

fn keep_workspace(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut workspace: forge_route::RunWorkspace,
) -> Option<parts::Items> {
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
        guide_limit: u32::try_from(workspace.workspace.repositories.len()).expect("bounded workspace"),
        token,
        size: workspace.size,
        writes: ::core::mem::replace(&mut workspace.writes, Box::new([])),
        holds: holds.into_boxed(),
        credentials: credentials.into_boxed(),
    };
    let inserted = domain.run_workspaces.insert((task, token), workspace);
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
