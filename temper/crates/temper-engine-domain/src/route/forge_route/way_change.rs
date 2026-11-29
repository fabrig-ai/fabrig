//! Read the recorded change policy against the jig core's retained charter settings.
use super::{Domain, tasks};
use temper_engine_domain_forge::change_way::WayCharter;
use temper_engine_domain_ways::work::change;
use temper_protocol_temper_dir as dir;

pub(super) use change::delegate;

pub(super) fn read(
    domain: &Domain,
    context: &tasks::RunContext,
    text: &[u8],
    producing_llm: Option<tasks::LlmChoice>,
) -> Option<change::RecordedChange> {
    change::read(domain.engine.core(), context, text, producing_llm)
}

pub(super) fn review_llm(row: &temper_engine_domain_forge::ChangeRow, number: u64) -> Option<&tasks::LlmChoice> {
    if let Some(choice) = &row.review_llm {
        return Some(choice);
    }
    // A shared review has the floor's number, not a way gate's number.
    row.way_policy.as_ref()?.gate(number)?.llm.as_ref()
}

pub(super) fn charter(domain: &Domain, task: u64, choice: dir::GateCharter) -> Option<WayCharter> {
    change::charter(domain.engine.core(), task, choice)
}
