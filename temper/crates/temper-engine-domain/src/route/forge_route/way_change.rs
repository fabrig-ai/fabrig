//! Read the recorded change policy from the work binding and offered settings.
use super::{Domain, tasks};
use temper_engine_domain_ways::work::change;

pub(super) use change::delegate;

pub(super) fn read(
    domain: &Domain,
    context: &tasks::RunContext,
    policy: (u64, Option<&[u8]>),
    text: &[u8],
    producing_llm: Option<tasks::LlmChoice>,
    reviewer: u32,
) -> Option<change::RecordedChange> {
    let (task, exit) = policy;
    let mut revision = domain.forge_charters.newest(context.project);
    let mut way = None;
    if task == context.task {
        if let Some(work) = &context.recipes {
            way = Some(work.name.as_ref());
            revision = context.work_charters.unwrap_or(work.revision);
        }
    } else {
        for ancestor in &context.lineage {
            if ancestor.task == task {
                if let Some(work) = &ancestor.work {
                    way = Some(work.name.as_ref());
                    revision = work.charters;
                }
                break;
            }
        }
    }
    let policy = change::Policy {
        catalogue: domain.models(),
        charters: &domain.forge_charters.offered,
        set: domain.forge_charters.set(context.project, revision),
        way,
    };
    change::read_for(&policy, context, exit, text, producing_llm, reviewer)
}

pub(super) fn review_llm(row: &temper_engine_domain_forge::ChangeRow, number: u64) -> Option<&tasks::LlmChoice> {
    if let Some(choice) = &row.review_llm {
        return Some(choice);
    }
    // A shared review has the floor's number, not a way gate's number.
    row.way_policy.as_ref()?.gate(number)?.llm.as_ref()
}
