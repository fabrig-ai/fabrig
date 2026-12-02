//! Select a work's documents beside its repositories (temper/docs/design/domain/documents/README.md, 2–5).
use super::{Env, Limits, forge, forge_change, tasks};
use forge::routing::{documents_reference as reference, documents_sibling};
use skein_forge::api::Repository;
use temper_engine_domain_boundary::{DocumentsItem, ForgeRepository};

/// The same directory index supplies the workspace item and its brief.
#[must_use]
pub fn workspace(
    forge: &forge::Domain,
    env: &Env<Limits>,
    context: &jig_domain_contract::parts::Preparation,
    root: u64,
    inherited: Option<(&forge::ChangeRow, &forge_change::Delegate)>,
    designs: &[forge::Name],
    repositories: &[ForgeRepository],
) -> Option<DocumentsItem> {
    let tasks::Executor::Agent { .. } = context.executor else { return None };
    let home = forge.home(context.project)?;
    let bound = env.limits.forge.name_bytes;
    let name = forge::routing::documents_directory(directory_index(repositories));
    if let Some((row, kind)) = inherited {
        if !reading(kind) {
            return None;
        }
        if let Some(pin) = row.handed_documents {
            // An offer's source ref is kept by temper even after the chat ends.
            let read = if let Some(source) = forge.documents(pin.task) {
                if source.repository != home.provider {
                    return None;
                }
                source.reference.clone()
            } else {
                let source_root = match forge.task_context(pin.task) {
                    Some(source) => source.root,
                    None => root,
                };
                reference(home, source_root, pin.task, bound)?
            };
            return forge.documents_item(home, name, read, Some(pin.commit), false, None);
        }
        let goal = row.goal?;
        let own = reference(home, root, goal, bound)?;
        let saved = record(forge, home.provider, goal, &own)?;
        let read = match saved.source {
            Some(source) => documents_sibling(&own, goal, source, bound)?,
            None => own,
        };
        return forge.documents_item(home, name, read, Some(saved.head?), false, None);
    }
    let work = context.task;
    let own = reference(home, root, work, bound)?;
    let saved = record(forge, home.provider, work, &own);
    if !writing(forge, work, home.provider, designs, repositories)
        && (saved.is_none() || !owns_plain_documents(forge, work))
    {
        return None;
    }
    if let Some(saved) = saved {
        if let Some(source) = saved.source {
            let read = documents_sibling(&own, work, source, bound)?;
            return forge.documents_item(home, name, read, saved.head, true, Some(own));
        }
        return forge.documents_item(home, name, own, saved.head, true, None);
    }
    forge.documents_item(home, name, own, None, true, None)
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

fn reading(kind: &forge_change::Delegate) -> bool {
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
