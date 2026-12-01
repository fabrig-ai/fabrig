//! A reattached attempt's durable workspace corroboration.
use super::{Domain, forge, tree_branch};
pub(super) use temper_engine_domain_procedures::workspace::documents::full_name;
use temper_engine_domain_procedures::workspace::documents::reference;
/// A reattached attempt has no volatile assignment claim. Its copy turn or
/// goal design writer slot is the durable corroboration of the writable item.
pub(super) fn reattached(domain: &Domain, task: u64, attempt: u64) -> Option<forge::Name> {
    let context = domain.forge.holding_task_context(task)?;
    let home = domain.forge.home(context.project)?;
    let root = context.root;
    let bound = domain.limits.forge.name_bytes;
    if let Some(copy) = domain.forge.copy(task)
        && copy.repository == forge::tag(home.provider.forge, home.provider.repository)
        && copy.turn?.attempt == attempt
    {
        return full_name(home.provider, &reference(home, root, task, bound)?, bound);
    }
    let goal = full_name(home.provider, &tree_branch(home, root, b'g', task, None, bound)?, bound)?;
    let hold = domain.forge.hold(&goal)?;
    if hold.task != task || hold.dot_goal == forge::DotGoal::Goal {
        return None;
    }
    for writer in &hold.design_writers {
        if writer.task == task && writer.attempt == attempt && !writer.rereading {
            return full_name(home.provider, &reference(home, root, task, bound)?, bound);
        }
    }
    None
}
