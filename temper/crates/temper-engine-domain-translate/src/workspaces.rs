//! Assembling a run's workspace and its proofs before the root claims them
//! (temper/docs/design/domain/agent/charter.md, 4; temper/docs/design/domain/documents/README.md, 2–5;
//! temper/docs/design/domain/worker/jobs.md, 2).
use super::{branch_what, effect_access, hub_name, resource_name, saved_tags, tree_branch};
use alloc::boxed::Box;
use forge::routing::{include_repository, workspace_repository};
use forge::workspace::ForgeWorkspace;
use jig_domain_authority as authority;
use jig_domain_core::Core;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;

pub mod documents;

#[derive(Debug)]
pub struct Workspace<'a> {
    pub core: &'a Core,
    pub forge: &'a forge::Domain,
    pub connector: u16,
}

#[derive(Hash, Debug)]
pub struct RunWorkspace {
    pub size: u32,
    pub workspace: ForgeWorkspace,
    /// The task holding the workspace: this one, or the change whose branch it inherits.
    pub workstream: u64,
    pub writes: Box<[authority::Write]>,
    pub names: Box<[forge::Name]>,
    pub designs: Box<[forge::Name]>,
    pub own_holds: Box<[forge::Name]>,
}

/// Resolve a run's repository tags and change ancestry before asking policy
/// or taking the connector writer slot.
#[expect(clippy::too_many_lines, reason = "one claim translates and checks all repository writes and holds")]
#[expect(clippy::manual_map, reason = "the step subset uses match to box an optional documents item")]
#[must_use]
pub fn run(domain: &Workspace<'_>, env: &Env<Limits>, context: &tasks::RunContext, root: u64) -> Option<RunWorkspace> {
    if context.executor == (tasks::Executor::Job { kind: forge::FINISH_KIND }) {
        let tasks::Party::Task(parent) = context.requester else { return None };
        let item = domain.forge.finish_item(parent, context.task)?;
        let size = u32::try_from(item.bytes).ok()?;
        if size > env.limits.journal.run_bytes {
            return None;
        }
        let push = item.push.clone();
        let mut repository = workspace_repository(item, push, Box::new([]))?;
        let mut writes: Box<[authority::Write]> = Box::new([]);
        let mut names: Box<[forge::Name]> = Box::new([]);
        if let Some(update) = domain.forge.change(parent)?.copy_update.as_ref() {
            repository.expected = Some(update.head);
            repository.save = None;
            let adopted = domain.forge.repository(repository.provider)?.for_project(context.project)?;
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(repository.push.as_deref()?, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(domain, &env.limits, &name) != Some(parent) {
                return None;
            }
            writes = Box::new([authority::Write {
                effect: workspace_effect(domain, &env.limits, &adopted, &name.what)?,
                held: authority::Writer::Ancestor,
            }]);
            names = Box::new([name]);
        }
        return Some(RunWorkspace {
            size,
            workspace: ForgeWorkspace {
                documents: None,
                rerun: rerun_bound(domain.forge, context.project),
                hook_timeout_max_seconds: hook_timeout_max_seconds(domain.forge, context.project),
                repositories: Box::new([repository]),
            },
            workstream: parent,
            writes,
            names,
            designs: Box::new([]),
            own_holds: Box::new([]),
        });
    }
    let parent = match context.requester {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    let change = match parent {
        Some(task) => domain.forge.change(task),
        None => None,
    };
    let inherited = match change {
        Some(row) => match row.delegate {
            Some((child, kind)) if child == context.task => Some((row, kind)),
            Some(_) | None => None,
        },
        None => None,
    };
    let modify = match context.executor {
        tasks::Executor::Agent { charter } => match domain.core.charter(charter) {
            Some(charter) => {
                if super::no_workspace(&charter.policy) {
                    return documents_only_workspace(domain, env, context, root, inherited);
                }
                charter.policy.modify
            }
            None => false,
        },
        tasks::Executor::Procedure { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => false,
    };
    let head_before = match inherited {
        Some((_, forge_change::Delegate::Head { before })) => Some(before),
        Some(_) | None => None,
    };
    if context.executor == (tasks::Executor::Job { kind: forge::HEAD_KIND }) && head_before.is_none() {
        return None;
    }
    let adopted = match inherited {
        Some((row, _)) => domain.forge.repository(row.repository),
        None => domain.forge.home(context.project),
    };
    if head_before.is_some() && adopted.is_none() {
        return None;
    }
    let mut selected = List::with_capacity(env.limits.forge.resources_per_task);
    if let Some(repository) = adopted {
        include_repository(&mut selected, repository)?;
    }
    let saved = saved_tags(&context.saved, domain.connector)?;
    if inherited.is_none() {
        for parameter in &context.spec.parameters {
            match parameter {
                tasks::Parameter::Resource { connector, resource, .. } if *connector == domain.connector => {
                    let repository = domain.forge.repository_tag(context.project, *resource)?;
                    include_repository(&mut selected, &repository)?;
                }
                tasks::Parameter::Resource { .. }
                | tasks::Parameter::Number { .. }
                | tasks::Parameter::Bytes { .. } => {}
            }
        }
        for tag in &saved {
            let Some(repository) = domain.forge.repository_tag(context.project, *tag) else {
                if adopted.is_some() {
                    return None;
                }
                continue;
            };
            include_repository(&mut selected, &repository)?;
        }
    }
    // The head job checks out its change's repository alone.
    if head_before.is_none() {
        let context_repositories =
            domain.forge.context_repositories(context.project, env.limits.forge.resources_per_task)?;
        for provider in &context_repositories {
            let repository = domain.forge.repository(*provider)?.for_project(context.project)?;
            include_repository(&mut selected, &repository)?;
        }
    }
    let mut workspace_bytes = 0_u64;
    let mut repositories = List::with_capacity(env.limits.forge.resources_per_task);
    let mut writes = List::with_capacity(env.limits.authority.writes);
    let mut names = List::with_capacity(env.limits.forge.resources_per_task);
    let mut designs = List::with_capacity(env.limits.forge.resources_per_task);
    let mut own_holds = List::with_capacity(env.limits.forge.resources_per_task);
    let mut key = context.task;
    for repository in &selected {
        let saved = saved.contains(&forge::tag(repository.provider.forge, repository.provider.repository));
        let run_branch = tree_branch(repository, root, b'r', context.task, None, env.limits.forge.name_bytes)?;
        let save = if let Some(copy) = domain.forge.copy(context.task)
            && copy.repository == forge::tag(repository.provider.forge, repository.provider.repository)
        {
            tree_branch(repository, root, b'p', context.task, None, env.limits.forge.name_bytes)?
        } else {
            tree_branch(repository, root, b's', context.task, None, env.limits.forge.name_bytes)?
        };
        let saved_branch = if saved { Some(save.clone()) } else { None };
        let mut seed = forge::items::Seed {
            project: context.project,
            modify,
            task: context.task,
            parent,
            repository: repository.provider,
            run_branch,
            saved_branch,
        };
        let mut item = domain.forge.workspace_item(seed.clone())?;
        // Only goal design delivery can fall back to a read-only checkout.
        if item.delivers
            && item.copy.is_none()
            && let Some(branch) = &item.push
            && !may_push(domain, env, context, repository, branch)
        {
            seed.modify = false;
            item = domain.forge.workspace_item(seed)?;
        }
        let mut push = item.push.take();
        let holder = item.holder;
        if let Some((row, _)) = inherited {
            key = row.task;
        }
        // Charge the per-repository save destination beside the selected item.
        workspace_bytes = workspace_bytes
            .checked_add(item.bytes)?
            .checked_add(skein_lib::len_u64(save.len()))?
            .checked_add(u64::try_from(size_of::<Option<Box<[u8]>>>()).ok()?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
        if inherited.is_none() {
            let permitted = match &push {
                Some(branch) => may_push(domain, env, context, repository, branch),
                None => false,
            };
            if !permitted {
                push = None;
            }
        }
        if let Some(branch) = &push {
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(branch, env.limits.forge.name_bytes)?,
            };
            let held = if holder.is_none()
                && !item.delivers
                && unheld_run_branch(domain, &env.limits, root, context.task, repository)?
            {
                push = None;
                None
            } else {
                let owner = holder.unwrap_or(context.task);
                let resource = hub_name(domain.connector, &name, &env.limits.tasks)?;
                if domain.core.tasks.holder(&resource) != Some(owner) {
                    return None;
                }
                if holder.is_some() {
                    Some(if item.copy.is_some() { authority::Writer::Task } else { authority::Writer::Ancestor })
                } else {
                    if let Some(existing) = domain.forge.hold(&name) {
                        if existing.task != context.task {
                            return None;
                        }
                    } else {
                        own_holds.push(name.clone()).ok()?;
                    }
                    Some(authority::Writer::Task)
                }
            };
            if let Some(held) = held {
                let effect = workspace_effect(domain, &env.limits, repository, &name.what)?;
                writes.push(authority::Write { effect, held }).ok()?;
                if item.landing.as_ref() == push.as_ref() {
                    designs.push(name).ok()?;
                } else {
                    names.push(name).ok()?;
                }
            }
        }
        if let Some(copy) = &item.copy {
            if push.is_none() || !may_push(domain, env, context, repository, &copy.offer) {
                return None;
            }
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(&copy.offer, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(domain, &env.limits, &name) != Some(context.task) {
                return None;
            }
            let effect = workspace_effect(domain, &env.limits, repository, &name.what)?;
            writes.push(authority::Write { effect, held: authority::Writer::Task }).ok()?;
            names.push(name).ok()?;
        }
        let mut checkout = workspace_repository(item, push, save)?;
        if let Some(before) = head_before {
            checkout.push.as_ref()?;
            checkout.expected = Some(before);
            checkout.save = None;
        }
        repositories.push(checkout).ok()?;
    }
    let documents = documents::workspace(
        domain.forge,
        &domain.core.tasks,
        env.limits.forge.name_bytes,
        context,
        root,
        inherited,
        designs.as_slice(),
        repositories.as_slice(),
    );
    if let Some(item) = &documents {
        workspace_bytes = workspace_bytes.checked_add(documents::item_bytes(item)?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
    }
    Some(RunWorkspace {
        size: u32::try_from(workspace_bytes).ok()?,
        workspace: ForgeWorkspace {
            documents: match documents {
                Some(item) => Some(Box::new(item)),
                None => None,
            },
            rerun: rerun_bound(domain.forge, context.project),
            hook_timeout_max_seconds: hook_timeout_max_seconds(domain.forge, context.project),
            repositories: repositories.into_boxed(),
        },
        workstream: key,
        writes: writes.into_boxed(),
        names: names.into_boxed(),
        designs: designs.into_boxed(),
        own_holds: own_holds.into_boxed(),
    })
}

// A charter that takes no repositories can still be given an offer's plain
// documents directory; no other workspace access changes for that charter.
fn documents_only_workspace(
    domain: &Workspace<'_>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    root: u64,
    inherited: Option<(&forge::ChangeRow, forge_change::Delegate)>,
) -> Option<RunWorkspace> {
    let mut workspace = empty(domain.forge, context);
    let has_offer_documents = match inherited {
        Some((row, _)) => row.handed_documents.is_some(),
        None => documents::owns_plain_documents(domain.forge, context.task),
    };
    if has_offer_documents
        && let Some(item) = documents::workspace(
            domain.forge,
            &domain.core.tasks,
            env.limits.forge.name_bytes,
            context,
            root,
            inherited,
            &[],
            &[],
        )
    {
        workspace.size = u32::try_from(documents::item_bytes(&item)?).ok()?;
        if workspace.size > env.limits.journal.run_bytes {
            return None;
        }
        workspace.workspace.documents = Some(Box::new(item));
        if let Some((row, _)) = inherited {
            workspace.workstream = row.task;
        }
    }
    Some(workspace)
}

#[must_use]
pub fn workspace_effect(
    domain: &Workspace<'_>,
    limits: &Limits,
    repository: &forge::Repository,
    what: &forge::What,
) -> Option<authority::Effect> {
    Some(authority::Effect {
        connector: domain.connector,
        kind: 2,
        name: resource_name(repository, what, limits.authority.segments)?,
        state: [0; 32],
        price: None,
        access: effect_access(repository, what, 2),
        additional: Box::new([]),
        guards: Box::new([]),
    })
}

/// The run or job takes its project's bound from the settings built at restore.
#[must_use]
pub fn rerun_bound(forge: &forge::Domain, project: u32) -> Option<u32> {
    use forge::settings::Flakes;
    match forge.landing_settings(project)?.flakes {
        Some(Flakes::Never) => Some(0),
        Some(Flakes::Rerun(processes)) => Some(processes),
        None => None,
    }
}

/// Reconstruct the connector's provisional writer projection from the
/// assignment only after the hub has durably admitted its writer slots.
/// Take the forge names and holds in the same decision as the engine's claim.
fn may_push(
    domain: &Workspace<'_>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    repository: &forge::Repository,
    branch: &[u8],
) -> bool {
    let Some(what) = branch_what(branch, env.limits.forge.name_bytes) else { return false };
    let Some(name) = resource_name(repository, &what, env.limits.authority.segments) else { return false };
    let mut findings = Queue::uncapped();
    domain.core.connector_run_write_admit(
        context,
        authority::Effect {
            connector: domain.connector,
            kind: 2,
            name,
            state: [0; 32],
            price: None,
            access: effect_access(repository, &what, 2),
            additional: Box::new([]),
            guards: Box::new([]),
        },
        env.wall,
        &mut findings,
    ) == authority::Answer::Allow
}

/// An older task can read a newly adopted repository without acquiring its run branch.
#[must_use]
pub fn unheld_run_branch(
    domain: &Workspace<'_>,
    limits: &Limits,
    root: u64,
    task: u64,
    repository: &forge::Repository,
) -> Option<bool> {
    let branch = tree_branch(repository, root, b'r', task, None, limits.forge.name_bytes)?;
    let name = forge::Name {
        forge: repository.provider.forge,
        repository: repository.provider.repository,
        what: branch_what(&branch, limits.forge.name_bytes)?,
    };
    Some(domain.core.tasks.holder(&hub_name(domain.connector, &name, &limits.tasks)?).is_none())
}

fn workspace_holder(domain: &Workspace<'_>, limits: &Limits, name: &forge::Name) -> Option<u64> {
    let resource = hub_name(domain.connector, name, &limits.tasks)?;
    domain.core.tasks.holder(&resource)
}

#[must_use]
pub fn hook_timeout_max_seconds(forge: &forge::Domain, project: u32) -> u32 {
    match forge.landing_settings(project) {
        Some(settings) => settings.hook_timeout_max_seconds,
        None => forge::settings::ProjectLanding::default().hook_timeout_max_seconds,
    }
}

#[must_use]
pub fn empty(forge: &forge::Domain, context: &tasks::RunContext) -> RunWorkspace {
    RunWorkspace {
        size: 0,
        workspace: ForgeWorkspace {
            hook_timeout_max_seconds: hook_timeout_max_seconds(forge, context.project),
            ..ForgeWorkspace::default()
        },
        workstream: context.task,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }
}
