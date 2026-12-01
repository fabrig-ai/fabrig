//! Select a work's documents beside its repositories (temper/docs/design/domain/documents/README.md, 2–5).
use crate::{branch_what, tree_branch};
use forge::routing::documents_reference as reference;
use forge::workspace::DocumentsItem;
use jig_domain_core_vocabulary::tasks;
use skein_forge::api::Repository;
use temper_engine_domain_forge as forge;

fn owns_plain_documents(forge: &forge::Domain, task: u64) -> bool {
    forge.documents(task).is_some() && forge.copy(task).is_none() && !forge.holds_goal_branch(task)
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
