//! Read the recorded change policy from the work binding and offered settings.
use super::{Domain, tasks};
use temper_engine_domain_ways::work::change;

pub(super) fn read(
    domain: &Domain,
    context: &tasks::RunContext,
    policy: (u64, Option<&[u8]>),
    text: &[u8],
    producing_llm: Option<tasks::LlmChoice>,
    reviewer: u32,
) -> Option<change::RecordedChange> {
    change::read(super::super::work_settings::policy(domain, context, policy), context, text, producing_llm, reviewer)
}
