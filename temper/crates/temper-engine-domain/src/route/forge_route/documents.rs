//! Select a work's documents beside its repositories (temper/docs/design/domain/documents/README.md, 2–5).
use super::{Domain, Env, Limits, branch_what, forge, forge_change, tasks, tree_branch};
use forge::routing::{documents_reference as reference, documents_sibling};
use skein_forge::api::Repository;

/// The same directory index supplies the workspace item and its brief.
pub(super) fn workspace(
    domain: &Domain,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    root: u64,
    inherited: Option<(&forge::ChangeRow, forge_change::Delegate)>,
    designs: &[forge::Name],
    repositories: &[crate::ForgeRepository],
) -> Option<crate::DocumentsItem> {
    let tasks::Executor::Agent { .. } = context.executor else { return None };
    let home = domain.forge.home(context.project)?;
    let bound = env.limits.forge.name_bytes;
    let name = forge::routing::documents_directory(directory_index(repositories));
    if let Some((row, kind)) = inherited {
        if !reading(kind) {
            return None;
        }
        if let Some(pin) = row.handed_documents {
            let source_root = domain.tasks().root(pin.task).unwrap_or(root);
            let read = reference(home, source_root, pin.task, bound)?;
            return domain.forge.documents_item(home, name, read, Some(pin.commit), false, None);
        }
        let goal = row.goal?;
        let own = reference(home, root, goal, bound)?;
        let documents = record(domain, home.provider, goal, &own)?;
        let head = documents.head?;
        let read = match documents.source {
            Some(source) => documents_sibling(&own, goal, source, bound)?,
            None => own,
        };
        return domain.forge.documents_item(home, name, read, Some(head), false, None);
    }
    let task = context.task;
    let own = reference(home, root, task, bound)?;
    let documents = record(domain, home.provider, task, &own);
    if !writing(domain, task, home.provider, designs, repositories)
        && (documents.is_none() || !owns_plain_documents(domain, task))
    {
        return None;
    }
    if let Some(row) = documents {
        if let Some(source) = row.source {
            let read = documents_sibling(&own, task, source, bound)?;
            return domain.forge.documents_item(home, name, read, row.head, true, Some(own));
        }
        return domain.forge.documents_item(home, name, own, row.head, true, None);
    }
    domain.forge.documents_item(home, name, own, None, true, None)
}

pub(super) fn owns_plain_documents(domain: &Domain, task: u64) -> bool {
    domain.forge.documents(task).is_some() && domain.forge.copy(task).is_none() && !domain.forge.holds_goal_branch(task)
}

pub(super) fn item_bytes(item: &crate::DocumentsItem) -> Option<u64> {
    let mut size = u64::try_from(size_of::<crate::DocumentsItem>()).ok()?;
    for bytes in [&item.name, &item.owner, &item.repository, &item.reference] {
        size = size.checked_add(skein_lib::len_u64(bytes.len()))?;
    }
    if let Some(destination) = &item.destination {
        size = size.checked_add(skein_lib::len_u64(destination.len()))?;
    }
    Some(size)
}

fn writing(
    domain: &Domain,
    task: u64,
    home: Repository,
    designs: &[forge::Name],
    repositories: &[crate::ForgeRepository],
) -> bool {
    for repository in repositories {
        if repository.provider == home && repository.copy.is_some() {
            return true;
        }
    }
    for name in designs {
        if name.forge == home.forge
            && name.repository == home.repository
            && let Some(hold) = domain.forge.hold(name)
            && hold.task == task
        {
            return hold.dot_goal != forge::DotGoal::Goal;
        }
    }
    false
}

fn record<'a>(domain: &'a Domain, home: Repository, task: u64, reference: &[u8]) -> Option<&'a forge::Documents> {
    let row = domain.forge.documents(task)?;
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

pub(crate) fn brief(
    domain: &Domain,
    task: u64,
    requester: tasks::Party,
    item: &crate::DocumentsItem,
) -> forge::DocumentsBrief {
    if item.writable {
        if domain.forge.copy(task).is_some() {
            return forge::DocumentsBrief::Chat;
        }
        return forge::DocumentsBrief::Work;
    }
    if let tasks::Party::Task(change) = requester
        && let Some(row) = domain.forge.change(change)
        && let Some(pin) = row.handed_documents
    {
        return forge::DocumentsBrief::Handed(pin);
    }
    forge::DocumentsBrief::Goal(forge::BriefCommit(item.start.expect("a read-only item pins a commit")))
}

pub(crate) fn directory_index(repositories: &[crate::ForgeRepository]) -> u64 {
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

pub(super) fn full_name(provider: Repository, reference: &[u8], bound: u32) -> Option<forge::Name> {
    Some(forge::Name { forge: provider.forge, repository: provider.repository, what: branch_what(reference, bound)? })
}

/// A reattached attempt has no volatile assignment claim. Its copy turn,
/// goal writer slot or own documents record corroborates the writable item.
pub(super) fn reattached(domain: &Domain, task: u64, attempt: u64) -> Option<forge::Name> {
    let home = domain.forge.home(domain.tasks().task(task)?.project)?;
    let root = domain.tasks().root(task)?;
    let bound = domain.limits.forge.name_bytes;
    if let Some(copy) = domain.forge.copy(task)
        && copy.repository == forge::tag(home.provider.forge, home.provider.repository)
        && copy.turn?.attempt == attempt
    {
        return full_name(home.provider, &reference(home, root, task, bound)?, bound);
    }
    let own = reference(home, root, task, bound)?;
    if owns_plain_documents(domain, task) && record(domain, home.provider, task, &own).is_some() {
        return full_name(home.provider, &own, bound);
    }
    let goal = full_name(home.provider, &tree_branch(home, root, b'g', task, None, bound)?, bound)?;
    let hold = domain.forge.hold(&goal)?;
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
