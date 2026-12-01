//! Select a work's documents beside its repositories (temper/docs/design/domain/documents/README.md, 2–5).
use crate::{branch_what, tree_branch};
use forge::routing::{documents_reference as reference, documents_sibling};
use forge::workspace::{DocumentsItem, ForgeRepository};
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::Repository;
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as forge_change;

/// The same directory index supplies the workspace item and its brief.
#[expect(clippy::too_many_arguments, reason = "one assembly read with its repository and design plans")]
pub(super) fn workspace(
    forge: &forge::Domain,
    core: &jig_domain_core::Core,
    bound: u32,
    context: &tasks::RunContext,
    root: u64,
    inherited: Option<(&forge::ChangeRow, forge_change::Delegate)>,
    designs: &[forge::Name],
    repositories: &[ForgeRepository],
) -> Option<DocumentsItem> {
    let tasks = &core.tasks;
    let tasks::Executor::Agent { .. } = context.executor else { return None };
    let home = forge.home(context.project)?;
    let name = forge::routing::documents_directory(directory_index(repositories));
    if let Some((row, kind)) = inherited {
        if !reading(kind) {
            return None;
        }
        if let Some(pin) = row.handed_documents {
            let source_root = tasks.root(pin.task).unwrap_or(root);
            let read = reference(home, source_root, pin.task, bound)?;
            return forge.documents_item(home, name, read, Some(pin.commit), false, None);
        }
        let goal = row.goal?;
        let own = reference(home, root, goal, bound)?;
        let documents = record(forge, home.provider, goal, &own)?;
        let head = documents.head?;
        let read = match documents.source {
            Some(source) => documents_sibling(&own, goal, source, bound)?,
            None => own,
        };
        return forge.documents_item(home, name, read, Some(head), false, None);
    }
    let task = context.task;
    let own = reference(home, root, task, bound)?;
    let documents = record(forge, home.provider, task, &own);
    if !writing(forge, task, home.provider, designs, repositories)
        && (documents.is_none() || !owns_plain_documents(forge, task))
    {
        return None;
    }
    if let Some(row) = documents {
        if let Some(source) = row.source {
            let read = documents_sibling(&own, task, source, bound)?;
            return forge.documents_item(home, name, read, row.head, true, Some(own));
        }
        return forge.documents_item(home, name, own, row.head, true, None);
    }
    forge.documents_item(home, name, own, None, true, None)
}

pub(super) fn owns_plain_documents(forge: &forge::Domain, task: u64) -> bool {
    forge.documents(task).is_some() && forge.copy(task).is_none() && !forge.holds_goal_branch(task)
}

pub(super) fn item_bytes(item: &DocumentsItem) -> Option<u64> {
    let mut size = u64::try_from(size_of::<DocumentsItem>()).ok()?;
    for bytes in [&item.name, &item.owner, &item.repository, &item.reference] {
        size = size.checked_add(skein_lib::len_u64(bytes.len()))?;
    }
    if let Some(destination) = &item.destination {
        size = size.checked_add(skein_lib::len_u64(destination.len()))?;
    }
    Some(size)
}

fn writing(
    forge: &forge::Domain,
    task: u64,
    home: Repository,
    designs: &[forge::Name],
    repositories: &[ForgeRepository],
) -> bool {
    for repository in repositories {
        if repository.provider == home && repository.copy.is_some() {
            return true;
        }
    }
    for name in designs {
        if name.forge == home.forge
            && name.repository == home.repository
            && let Some(hold) = forge.hold(name)
            && hold.task == task
        {
            return hold.dot_goal != forge::DotGoal::Goal;
        }
    }
    false
}

fn record<'a>(forge: &'a forge::Domain, home: Repository, task: u64, reference: &[u8]) -> Option<&'a forge::Documents> {
    let row = forge.documents(task)?;
    if row.repository == home && row.reference.as_ref() == reference { Some(row) } else { None }
}

fn reading(kind: forge_change::Delegate) -> bool {
    match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Gate { .. } => true,
        forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => false,
    }
}

#[must_use]
pub fn brief(forge: &forge::Domain, task: u64, requester: tasks::Party, item: &DocumentsItem) -> forge::DocumentsBrief {
    if item.writable {
        if forge.copy(task).is_some() {
            return forge::DocumentsBrief::Chat;
        }
        return forge::DocumentsBrief::Work;
    }
    if let tasks::Party::Task(change) = requester
        && let Some(row) = forge.change(change)
        && let Some(pin) = row.handed_documents
    {
        return forge::DocumentsBrief::Handed(pin);
    }
    forge::DocumentsBrief::Goal(forge::BriefCommit(item.start.expect("a read-only item pins a commit")))
}

#[must_use]
pub fn directory_index(repositories: &[ForgeRepository]) -> u64 {
    // At most one candidate is taken by each repository, even when names repeat.
    let last = skein_lib::len_u64(repositories.len()).saturating_add(1);
    'candidate: for index in 1..=last {
        let candidate = forge::routing::documents_directory(index);
        for repository in repositories {
            if repository.name == candidate {
                continue 'candidate;
            }
        }
        return index;
    }
    unreachable!("a workspace always has a free documents directory name")
}

#[must_use]
pub fn full_name(provider: Repository, reference: &[u8], bound: u32) -> Option<forge::Name> {
    Some(forge::Name { forge: provider.forge, repository: provider.repository, what: branch_what(reference, bound)? })
}

/// A reattached attempt has no volatile assignment claim. Its project comes from
/// the restored proof; the forge keeps its copy turn, goal writer or documents row.
#[must_use]
pub fn reattached(forge: &forge::Domain, project: u32, task: u64, bound: u32, attempt: u64) -> Option<forge::Name> {
    let home = forge.home(project)?;
    if let Some(saved) = forge.documents(task)
        && saved.repository == home.provider
        && owns_plain_documents(forge, task)
    {
        return full_name(home.provider, &saved.reference, bound);
    }
    let root = forge.holding_context(task)?.root;
    if let Some(copy) = forge.copy(task)
        && copy.repository == forge::tag(home.provider.forge, home.provider.repository)
        && copy.turn?.attempt == attempt
    {
        return full_name(home.provider, &reference(home, root, task, bound)?, bound);
    }
    let own = reference(home, root, task, bound)?;
    let goal = full_name(home.provider, &tree_branch(home, root, b'g', task, None, bound)?, bound)?;
    let hold = forge.hold(&goal)?;
    if hold.task != task || hold.dot_goal == forge::DotGoal::Goal {
        return None;
    }
    for writer in &hold.design_writers {
        if writer.task == task && writer.attempt == attempt && !writer.rereading {
            return full_name(home.provider, &own, bound);
        }
    }
    None
}
