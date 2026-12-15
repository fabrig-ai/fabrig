//! Workspaces and writable resources selected before a worker claim.
use alloc::boxed::Box;
use forge::routing::{
    branch_what, effect_access, hub_name, include_repository, resource_name, saved_tags, tree_branch,
    workspace_repository,
};
use jig_domain_contract::parts;
use jig_domain_core_vocabulary::{authority, tasks};
use skein_lib::{Env, List};
use temper_engine_domain_boundary::{ForgeRepository, ForgeStart, ForgeWorkspace};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;
use temper_engine_domain_limits::Limits;
pub mod documents;
pub mod preparation;

fn inspect_only(repository: &mut ForgeRepository) {
    // A design writer may merge a saved run head into g. An inspector just reads g
    // (or the explicitly selected saved branch).
    if repository.delivers
        && let ForgeStart::Base(_) | ForgeStart::Merge { .. } = repository.start
    {
        let branch = repository.landing.take().expect("design delivery lands into its goal branch");
        repository.start = ForgeStart::Branch(branch);
    }
    repository.delivers = false;
    repository.push = None;
    repository.save = None;
    repository.landing = None;
    repository.pin = None;
}

/// Resolve a run's repository tags and change ancestry before asking policy
/// or taking the connector writer slot.
#[expect(clippy::too_many_lines, reason = "one claim translates and checks all repository writes and holds")]
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional documents without a closure")]
pub fn run_workspace(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    context: &parts::Preparation,
) -> Option<WorkspacePlan> {
    if context.executor == (tasks::Executor::Job { kind: forge::PUBLISH_WAYS_KIND }) {
        return publication_workspace(forge, env, context);
    }
    if context.executor == (tasks::Executor::Job { kind: forge::FINISH_KIND }) {
        let tasks::Party::Task(parent) = context.requester else { return None };
        let item = forge.finish_item(parent, context.task)?;
        let size = u32::try_from(item.bytes).ok()?;
        if size > env.limits.journal.run_bytes {
            return None;
        }
        let push = item.push.clone();
        let mut repository = workspace_repository(item, push, Box::new([]))?;
        let mut writes: Box<[authority::Write]> = Box::new([]);
        let mut names: Box<[forge::Name]> = Box::new([]);
        if let Some(update) = forge.change(parent)?.copy_update.as_ref() {
            repository.expected = Some(update.head);
            repository.save = None;
            let adopted = forge.repository(repository.provider)?.for_project(context.project)?;
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(repository.push.as_deref()?, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(forge, connector, &env.limits, &name) != Some(parent) {
                return None;
            }
            writes = Box::new([authority::Write {
                effect: workspace_effect(connector, &env.limits, &adopted, &name.what)?,
                held: authority::Writer::Ancestor,
            }]);
            names = Box::new([name]);
        }
        return Some(WorkspacePlan::required(RunWorkspace {
            size,
            workspace: ForgeWorkspace {
                files: None,
                documents: None,
                rerun: rerun_bound(forge, context.project),
                hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
                repositories: Box::new([repository]),
            },
            workstream: parent,
            writes,
            names,
            designs: Box::new([]),
            own_holds: Box::new([]),
        }));
    }
    if context.executor == (tasks::Executor::Job { kind: forge::LAND_KIND }) {
        return land_workspace(forge, connector, env, context);
    }
    let root = context.root;
    let may_write = context.write_verdict == authority::Answer::Allow;
    let parent = match context.requester {
        tasks::Party::Task(task) => Some(task),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    let change = match parent {
        Some(task) => forge.change(task),
        None => None,
    };
    let inherited = match change {
        Some(row) => match &row.delegate {
            Some((child, kind)) if *child == context.task => Some((row, kind)),
            Some(_) | None => None,
        },
        None => None,
    };
    let modify = if let Some(policy) = context.workspace_policy {
        if workspace_disabled(policy) {
            if context.executor == (tasks::Executor::Job { kind: forge::WRITE_KIND }) {
                return None;
            }
            return documents_only_workspace(forge, env, context, inherited);
        }
        policy.modify
    } else {
        false
    };
    let head_before = match inherited {
        Some((_, forge_change::Delegate::Head { before })) => Some(before),
        Some(_) | None => None,
    };
    let write = context.executor == (tasks::Executor::Job { kind: forge::WRITE_KIND });
    let pinned = if write {
        let Some((row, forge_change::Delegate::Produce)) = inherited else { return None };
        forge.written_parameter(row.task)?;
        Some(row.kept.as_ref()?)
    } else {
        head_before
    };
    if context.executor == (tasks::Executor::Job { kind: forge::HEAD_KIND }) && head_before.is_none() {
        return None;
    }
    let adopted = match inherited {
        Some((row, _)) => forge.repository(row.repository),
        None => forge.home(context.project),
    };
    if pinned.is_some() && adopted.is_none() {
        return None;
    }
    let saved = saved_tags(&context.saved, connector)?;
    let parameters: &[tasks::Parameter] = if inherited.is_none() { &context.spec.parameters } else { &[][..] };
    let extra_saved: &[u64] = if inherited.is_none() { &saved } else { &[][..] };
    let selected = select_repositories(
        forge,
        connector,
        env,
        context.project,
        adopted,
        parameters,
        extra_saved,
        pinned.is_none(),
    )?;
    let mut workspace_bytes = 0_u64;
    let mut repositories = List::with_capacity(env.limits.forge.resources_per_task);
    let mut writes = List::with_capacity(env.limits.authority.writes);
    let mut names = List::with_capacity(env.limits.forge.resources_per_task);
    let mut designs = List::with_capacity(env.limits.forge.resources_per_task);
    let mut own_holds = List::with_capacity(env.limits.forge.resources_per_task);
    let mut optional_writes = List::with_capacity(env.limits.authority.writes);
    let mut pushes = List::with_capacity(env.limits.forge.resources_per_task);
    let mut key = context.task;
    for repository in &selected {
        let saved = saved.contains(&forge::tag(repository.provider.forge, repository.provider.repository));
        let run_branch = tree_branch(repository, root, b'r', context.task, None, env.limits.forge.name_bytes)?;
        let save = if let Some(copy) = forge.copy(context.task)
            && copy.repository == forge::tag(repository.provider.forge, repository.provider.repository)
        {
            tree_branch(repository, root, b'p', context.task, None, env.limits.forge.name_bytes)?
        } else {
            tree_branch(repository, root, b's', context.task, None, env.limits.forge.name_bytes)?
        };
        let saved_branch = if saved { Some(save.clone()) } else { None };
        let seed = forge::items::Seed {
            project: context.project,
            modify: modify && may_write,
            task: context.task,
            parent,
            repository: repository.provider,
            run_branch,
            saved_branch,
        };
        let mut item = if write {
            if !repository.kinds.push {
                return None;
            }
            let (row, _) = inherited?;
            forge.prepare_item(row.repository, row.branch.clone(), *pinned?, row.task)?
        } else {
            forge.workspace_item(seed)?
        };
        // Change delegates and copies need their branch to do their work.
        let skippable = inherited.is_none() && item.copy.is_none();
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
        if skippable && !(modify && may_write) {
            push = None;
        }
        if let Some(branch) = &push {
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(branch, env.limits.forge.name_bytes)?,
            };
            let mut take_hold = false;
            let held = if holder.is_none()
                && !item.delivers
                && unheld_run_branch(forge, connector, &env.limits, root, context.task, repository)?
            {
                push = None;
                None
            } else {
                let owner = holder.unwrap_or(context.task);
                let resource = hub_name(connector, &name, &env.limits.tasks)?;
                if forge.resource_holder(&resource) != Some(owner) {
                    return None;
                }
                if holder.is_some() {
                    Some(if item.copy.is_some() { authority::Writer::Task } else { authority::Writer::Ancestor })
                } else {
                    if let Some(existing) = forge.hold(&name) {
                        if existing.task != context.task {
                            return None;
                        }
                    } else {
                        take_hold = true;
                    }
                    Some(authority::Writer::Task)
                }
            };
            if let Some(held) = held {
                let Some(effect) = workspace_effect(connector, &env.limits, repository, &name.what) else {
                    if !skippable {
                        return None;
                    }
                    // A push the authority name cannot fit cannot be offered. The checkout still fits.
                    let mut checkout = workspace_repository(item, push, save)?;
                    inspect_only(&mut checkout);
                    repositories.push(checkout).ok()?;
                    continue;
                };
                let write = authority::Write { effect, held };
                let design = item.landing.as_ref() == push.as_ref();
                if skippable {
                    // A goal's design writers are kept beside its exclusive writer slot.
                    let slot = if design { None } else { Some(hub_name(connector, &name, &env.limits.tasks)?) };
                    optional_writes.push(parts::OptionalWrite { write, hold: slot }).ok()?;
                    pushes
                        .push(OptionalPush { repository: repositories.len(), name: name.clone(), own_hold: take_hold })
                        .ok()?;
                } else {
                    writes.push(write).ok()?;
                    if take_hold {
                        own_holds.push(name.clone()).ok()?;
                    }
                }
                if design {
                    designs.push(name).ok()?;
                } else if !skippable {
                    names.push(name).ok()?;
                }
            }
        }
        if let Some(copy) = &item.copy {
            if push.is_none() || !may_write {
                return None;
            }
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(&copy.offer, env.limits.forge.name_bytes)?,
            };
            if workspace_holder(forge, connector, &env.limits, &name) != Some(context.task) {
                return None;
            }
            let effect = workspace_effect(connector, &env.limits, repository, &name.what)?;
            writes.push(authority::Write { effect, held: authority::Writer::Task }).ok()?;
            names.push(name).ok()?;
        }
        let mut checkout = workspace_repository(item, push, save)?;
        if let Some(before) = pinned {
            checkout.push.as_ref()?;
            checkout.expected = Some(*before);
            checkout.save = None;
        }
        repositories.push(checkout).ok()?;
    }
    let documents = if write {
        None
    } else {
        documents::workspace(forge, env, context, root, inherited, designs.as_slice(), repositories.as_slice())
    };
    if let Some(item) = &documents {
        workspace_bytes = workspace_bytes.checked_add(documents::item_bytes(item)?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
    }
    let files = if let tasks::Executor::Agent { .. } = context.executor
        && let tasks::Party::Person(_) = context.requester
        && has_copy(repositories.as_slice())
    {
        let item = files_item(forge, env, context.task, repositories.as_slice());
        workspace_bytes = workspace_bytes.checked_add(files_bytes(&item)?)?;
        if workspace_bytes > u64::from(env.limits.journal.run_bytes) {
            return None;
        }
        Some(Box::new(item))
    } else {
        None
    };
    let run = RunWorkspace {
        size: u32::try_from(workspace_bytes).ok()?,
        workspace: ForgeWorkspace {
            files,
            documents: match documents {
                Some(item) => Some(Box::new(item)),
                None => None,
            },
            rerun: rerun_bound(forge, context.project),
            hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
            repositories: repositories.into_boxed(),
        },
        workstream: key,
        writes: writes.into_boxed(),
        names: names.into_boxed(),
        designs: designs.into_boxed(),
        own_holds: own_holds.into_boxed(),
    };
    Some(WorkspacePlan {
        run,
        optional_writes: optional_writes.into_boxed(),
        pushes: pushes.into_boxed(),
        dropped_design: false,
    })
}

/// Kind 10 takes only the parent procedure's landing branch. Its exact old
/// tip is taken from the retained spec, not from a new engine observation.
fn land_workspace(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    context: &parts::Preparation,
) -> Option<WorkspacePlan> {
    use forge::jobs::{self, Land};
    let tasks::Party::Task(parent) = context.requester else { return None };
    let request = jobs::land_request(&context.spec.job.as_ref()?.bytes)?;
    let provider = match request.land {
        Land::Member(member) => {
            let row = forge.change(parent)?;
            if member.change != parent || row.base != request.branch {
                return None;
            }
            row.repository
        }
        Land::Commit(commit) => {
            let row = forge.landing(parent)?;
            let member =
                row.landing.members.get(usize::from(temper_engine_domain_forge_landing::top(&row.landing)?))?;
            if !row.direct
                || row.landing.project != context.project
                || row.landing.branch != request.branch
                || row.landing.round.ending.is_some()
                || member.base != Some(request.tip)
                || member.candidate != Some(commit.commit)
            {
                return None;
            }
            let repository = member.repository;
            skein_forge::api::Repository { forge: repository.forge, repository: repository.repository }
        }
    };
    let adopted = forge.repository(provider)?.for_project(context.project)?;
    if !adopted.kinds.push {
        return None;
    }
    let name = forge::Name {
        forge: provider.forge,
        repository: provider.repository,
        what: branch_what(&request.branch, env.limits.forge.name_bytes)?,
    };
    // jig checks that this hold covers the job before taking its writer slot.
    let holder = workspace_holder(forge, connector, &env.limits, &name)?;
    let item = forge.prepare_item(provider, request.branch, request.tip, holder)?;
    let size = u32::try_from(item.bytes).ok()?;
    if size > env.limits.journal.run_bytes {
        return None;
    }
    let push = item.push.clone();
    let mut checkout = workspace_repository(item, push, Box::new([]))?;
    checkout.expected = Some(request.tip);
    checkout.save = None;
    Some(WorkspacePlan::required(RunWorkspace {
        size,
        workspace: ForgeWorkspace {
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
            repositories: Box::new([checkout]),
        },
        workstream: parent,
        writes: Box::new([authority::Write {
            effect: workspace_effect(connector, &env.limits, &adopted, &name.what)?,
            held: if holder == context.task { authority::Writer::Task } else { authority::Writer::Ancestor },
        }]),
        names: Box::new([name]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }))
}

// Taking documents never grants a repository checkout to a charter without one.
fn documents_only_workspace(
    forge: &forge::Domain,
    env: &Env<Limits>,
    context: &parts::Preparation,
    inherited: Option<(&forge::ChangeRow, &forge_change::Delegate)>,
) -> Option<WorkspacePlan> {
    let mut run = crate::status::workspace(&env.limits.forge, context.task);
    let offered = match inherited {
        Some((row, _)) => row.handed_documents.is_some(),
        None => documents::owns_plain_documents(forge, context.task),
    };
    if offered && let Some(item) = documents::workspace(forge, env, context, context.root, inherited, &[], &[]) {
        run.size = u32::try_from(documents::item_bytes(&item)?).ok()?;
        if run.size > env.limits.journal.run_bytes {
            return None;
        }
        run.workspace.documents = Some(Box::new(item));
        if let Some((row, _)) = inherited {
            run.workstream = row.task;
        }
    }
    Some(WorkspacePlan::required(run))
}

#[expect(
    clippy::too_many_arguments,
    reason = "repository selection joins the workspace sources and its expansion mode"
)]
fn select_repositories(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    project: u32,
    adopted: Option<&forge::Repository>,
    parameters: &[tasks::Parameter],
    saved: &[u64],
    include_context: bool,
) -> Option<List<forge::Repository>> {
    let mut selected = List::with_capacity(env.limits.forge.resources_per_task);
    if let Some(repository) = adopted {
        include_repository(&mut selected, repository)?;
    }
    for parameter in parameters {
        match parameter {
            tasks::Parameter::Resource { connector: reported, resource, .. } if *reported == connector => {
                let repository = forge.repository_tag(project, *resource)?;
                include_repository(&mut selected, &repository)?;
            }
            tasks::Parameter::Resource { .. } | tasks::Parameter::Number { .. } | tasks::Parameter::Bytes { .. } => {}
        }
    }
    for tag in saved {
        let Some(repository) = forge.repository_tag(project, *tag) else {
            if adopted.is_some() {
                return None;
            }
            continue;
        };
        include_repository(&mut selected, &repository)?;
    }
    // The head and write jobs check out their change's repository alone.
    if include_context {
        let context_repositories = forge.context_repositories(project, env.limits.forge.resources_per_task)?;
        for provider in &context_repositories {
            let repository = forge.repository(*provider)?.for_project(project)?;
            include_repository(&mut selected, &repository)?;
        }
    }
    Some(selected)
}

fn has_copy(repositories: &[ForgeRepository]) -> bool {
    for repository in repositories {
        if repository.copy.is_some() {
            return true;
        }
    }
    false
}

fn repository_names(repositories: &[ForgeRepository]) -> List<&[u8]> {
    let mut names = List::with_capacity(u32::try_from(repositories.len()).expect("bounded repository count"));
    for repository in repositories {
        names.push(repository.name.as_ref()).expect("one name per repository");
    }
    names
}

fn files_directory(base: &[u8], repositories: &[&[u8]]) -> Box<[u8]> {
    forge::routing::directory_name(base, forge::routing::directory_index(base, repositories))
}

fn files_item(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    repositories: &[ForgeRepository],
) -> forge::workspace::FilesItem {
    let names = repository_names(repositories);
    forge::workspace::FilesItem {
        received: files_directory(forge::routing::RECEIVED_DIRECTORY, names.as_slice()),
        to_hand: files_directory(forge::routing::TO_HAND_DIRECTORY, names.as_slice()),
        waiting: forge.waiting_file_items(task),
        hand: forge::workspace::HandBounds {
            file_bytes: env.limits.forge.chat_file_bytes,
            files: env.limits.forge.chat_hand_files,
            bytes: env.limits.forge.chat_hand_bytes,
        },
    }
}

fn files_bytes(item: &forge::workspace::FilesItem) -> Option<u64> {
    let mut bytes =
        size_of::<forge::workspace::FilesItem>().checked_add(item.received.len())?.checked_add(item.to_hand.len())?;
    bytes = bytes.checked_add(size_of_val(item.waiting.as_ref()))?;
    for file in &item.waiting {
        bytes = bytes.checked_add(file.name.len())?;
    }
    u64::try_from(bytes).ok()
}

/// Use the same repository sources and directory names before a chat has an assignment.
#[must_use]
pub fn received_directory(
    forge: &forge::Domain,
    env: &Env<Limits>,
    connector: u16,
    context: &tasks::RunContext,
) -> Option<Box<[u8]>> {
    let saved = saved_tags(&context.saved, connector)?;
    let selected = select_repositories(
        forge,
        connector,
        env,
        context.project,
        forge.home(context.project),
        &context.spec.parameters,
        &saved,
        true,
    )?;
    let mut names = List::with_capacity(selected.len());
    for repository in &selected {
        names.push(repository.name.as_ref()).expect("one name per selected repository");
    }
    Some(files_directory(forge::routing::RECEIVED_DIRECTORY, names.as_slice()))
}

// Unlike an ordinary workspace write, this takes no writable resource hold.
// The only write it can ask for is a fenced, absent-ref publication.
fn publication_workspace(
    forge: &forge::Domain,
    env: &Env<Limits>,
    context: &parts::Preparation,
) -> Option<WorkspacePlan> {
    let tasks::Party::Task(task) = context.requester else { return None };
    let (_, row) = forge.ways_write(task)?;
    let target = row.target.as_ref()?;
    let base = row.base?;
    let adopted = forge.home(context.project)?;
    if context.write_verdict != authority::Answer::Allow
        || target.job != Some(context.task)
        || target.settling
        || row.problem.is_some()
        || (if let Some(proposal) = target.proposal { proposal.attempt != context.attempt } else { false })
        || adopted.provider != row.repository
        || !adopted.kinds.push
        || !adopted.kinds.branch
        || adopted.role == forge::Role::Context
        || target.branch.starts_with(&adopted.prefix)
    {
        return None;
    }
    let item = forge.publication_item(adopted, base)?;
    let size = u32::try_from(item.bytes.checked_add(skein_lib::len_u64(target.branch.len()))?).ok()?;
    if size > env.limits.journal.run_bytes {
        return None;
    }
    let mut repository = workspace_repository(item, None, Box::new([]))?;
    repository.start = ForgeStart::PublishWays { base, branch: target.branch.clone() };
    Some(WorkspacePlan::required(RunWorkspace {
        size,
        workspace: ForgeWorkspace {
            files: None,
            documents: None,
            rerun: None,
            hook_timeout_max_seconds: env.limits.forge.hook_ceiling_seconds(),
            repositories: Box::new([repository]),
        },
        workstream: task,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }))
}

#[must_use]
pub fn workspace_disabled(policy: parts::WorkspacePolicy) -> bool {
    temper_engine_domain_room::asking(policy.tools) || !(policy.inspect || policy.modify || policy.shell)
}

#[must_use]
pub fn workspace_effect(
    connector: u16,
    limits: &Limits,
    repository: &forge::Repository,
    what: &forge::What,
) -> Option<authority::Effect> {
    Some(authority::Effect {
        connector,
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

#[expect(clippy::type_complexity, reason = "the connector claim carries paired bounded names and ancestor holders")]
#[must_use]
pub fn claimed_writes(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    workspace: &ForgeWorkspace,
) -> Option<(Box<[forge::Name]>, Box<[forge::Name]>, Box<[u64]>)> {
    let mut writes = List::with_capacity(env.limits.forge.resources_per_task);
    let mut designs = List::with_capacity(env.limits.forge.resources_per_task);
    let mut holders = List::with_capacity(env.limits.forge.resources_per_task);
    for repository in &workspace.repositories {
        let mut branches = List::with_capacity(env.limits.forge.resources_per_task);
        if let Some(push) = &repository.push {
            branches.push(push.clone()).ok()?;
        }
        for prefix in &repository.prefixes {
            branches.push(prefix.clone()).ok()?;
        }
        if let Some(copy) = &repository.copy {
            branches.push(copy.offer.clone()).ok()?;
        }
        for push in &branches {
            let name = forge::Name {
                forge: repository.provider.forge,
                repository: repository.provider.repository,
                what: branch_what(push, env.limits.forge.name_bytes)?,
            };
            let holder = forge.resource_holder(&hub_name(connector, &name, &env.limits.tasks)?)?;
            if holder != task {
                holders.push(holder).ok()?;
            }
            if repository.landing.as_ref() == Some(push) {
                designs.push(name).ok()?;
            } else {
                writes.push(name).ok()?;
            }
        }
    }
    Some((writes.into_boxed(), designs.into_boxed(), holders.into_boxed()))
}

#[must_use]
pub fn workspace_holder(forge: &forge::Domain, connector: u16, limits: &Limits, name: &forge::Name) -> Option<u64> {
    let resource = hub_name(connector, name, &limits.tasks)?;
    forge.resource_holder(&resource)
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

/// One retained workspace and its skippable branch pushes (jig/docs/design/domain/engine/preparation.md, 3–4).
#[derive(Hash, Debug)]
#[expect(clippy::partial_pub_fields, reason = "only the forge claim route applies the pending choices")]
pub struct WorkspacePlan {
    pub run: RunWorkspace,
    pub optional_writes: Box<[parts::OptionalWrite]>,
    pushes: Box<[OptionalPush]>,
    pub dropped_design: bool,
}

#[derive(Hash, Debug)]
struct OptionalPush {
    repository: u32,
    name: forge::Name,
    own_hold: bool,
}

impl WorkspacePlan {
    #[must_use]
    pub fn required(run: RunWorkspace) -> Self {
        Self { run, optional_writes: Box::new([]), pushes: Box::new([]), dropped_design: false }
    }

    pub fn select_pushes(&mut self, resources: u32, optional: &[bool]) -> Option<()> {
        if self.pushes.len() != optional.len() {
            return None;
        }
        if optional.is_empty() {
            return Some(());
        }
        let mut names = List::from_boxed(core::mem::replace(&mut self.run.names, Box::new([])));
        names.raise(resources);
        let mut own_holds = List::from_boxed(core::mem::replace(&mut self.run.own_holds, Box::new([])));
        own_holds.raise(resources);
        let mut dropped_designs = List::with_capacity(resources);
        for (choice, keep) in core::mem::replace(&mut self.pushes, Box::new([])).into_iter().zip(optional) {
            let repository = self.run.workspace.repositories.get_mut(skein_lib::usize_of(choice.repository))?;
            if *keep {
                if choice.own_hold {
                    own_holds.push(choice.name.clone()).ok()?;
                }
                if !self.run.designs.contains(&choice.name) {
                    names.push(choice.name).ok()?;
                }
            } else {
                if self.run.designs.contains(&choice.name) {
                    dropped_designs.push(choice.name).ok()?;
                    if let Some(documents) = &self.run.workspace.documents
                        && documents.writable
                        && documents.provider == repository.provider
                    {
                        self.run.workspace.documents = None;
                    }
                }
                inspect_only(repository);
            }
        }
        self.run.names = names.into_boxed();
        self.run.own_holds = own_holds.into_boxed();
        if !dropped_designs.is_empty() {
            let mut designs = List::with_capacity(resources);
            for name in core::mem::replace(&mut self.run.designs, Box::new([])) {
                if !dropped_designs.as_slice().contains(&name) {
                    designs.push(name).ok()?;
                }
            }
            self.dropped_design = designs.is_empty();
            self.run.designs = designs.into_boxed();
        }
        Some(())
    }
}

/// An older task can read a newly adopted repository without acquiring its run branch.
#[must_use]
pub fn unheld_run_branch(
    forge: &forge::Domain,
    connector: u16,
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
    Some(forge.resource_holder(&hub_name(connector, &name, &limits.tasks)?).is_none())
}
