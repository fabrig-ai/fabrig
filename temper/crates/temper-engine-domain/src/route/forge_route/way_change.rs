//! Read the recorded change policy against the jig core's retained charter settings.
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
    change::read_for(domain.engine.core(), context, policy, text, producing_llm, reviewer)
}
