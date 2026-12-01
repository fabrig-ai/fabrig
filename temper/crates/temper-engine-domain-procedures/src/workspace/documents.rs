//! Select a work's documents beside its repositories (temper/docs/design/domain/documents/README.md, 2–5).
use super::{Env, Limits, branch_what, forge, forge_change, tasks, tree_branch};
use alloc::boxed::Box;
use skein_forge::api::Repository;
use skein_lib::bytes;
use temper_engine_domain_boundary::{DocumentsItem, ForgeRepository};

/// The same directory index supplies the workspace item and its brief.
#[must_use]
pub fn workspace(
    forge: &forge::Domain,
    env: &Env<Limits>,
    context: &jig_domain_contract::parts::Preparation,
    root: u64,
    inherited: Option<(&forge::ChangeRow, forge_change::Delegate)>,
    designs: &[forge::Name],
    repositories: &[ForgeRepository],
) -> Option<DocumentsItem> {
    let tasks::Executor::Agent { .. } = context.executor else { return None };
    let home = forge.home(context.project)?;
    let (work, writable) = match inherited {
        Some((row, kind)) => (reading_goal(row, kind)?, false),
        None if writing(forge, context.task, home.provider, designs, repositories) => (context.task, true),
        None => return None,
    };
    let reference = reference(home, root, work, env.limits.forge.name_bytes)?;
    forge.documents_item(
        home,
        work,
        reference,
        forge::routing::documents_directory(directory_index(repositories)),
        writable,
    )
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

fn reading_goal(row: &forge::ChangeRow, kind: forge_change::Delegate) -> Option<u64> {
    match kind {
        forge_change::Delegate::Produce
        | forge_change::Delegate::Repair(_)
        | forge_change::Delegate::Resolve { .. }
        | forge_change::Delegate::Gate { .. } => row.goal,
        forge_change::Delegate::Merge { .. }
        | forge_change::Delegate::Close
        | forge_change::Delegate::Head { .. }
        | forge_change::Delegate::Finish => None,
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

#[must_use]
pub fn reference(home: &forge::Repository, root: u64, work: u64, bound: u32) -> Option<Box<[u8]>> {
    const PREFIX: &[u8] = b"refs/temper/";
    let limit = bound.min(1024).checked_sub(u32::try_from(PREFIX.len()).ok()?)?;
    let branch = tree_branch(home, root, b'd', work, None, limit)?;
    Some(bytes::concat(&[PREFIX, &branch]))
}

#[must_use]
pub fn full_name(provider: Repository, reference: &[u8], bound: u32) -> Option<forge::Name> {
    Some(forge::Name { forge: provider.forge, repository: provider.repository, what: branch_what(reference, bound)? })
}
