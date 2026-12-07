//! Total vocabulary and configuration translations (jig's domain/root.md, 6).
use crate::Call;
use crate::domain::Domain;
use crate::limits::Limits;
use crate::route::host_route;
use crate::{CallAnswer, Decision};
use jig_domain_link::JobBound;
use skein_lib::{Env, ReplyTo};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::calls::{call_answer_payload, call_payload_answer};
pub(crate) use temper_engine_domain_translate::calls::{core_call, named_call};
pub use temper_engine_domain_translate::configuration::{Config, forge_declaration};
pub use temper_engine_domain_translate::landing_policy::{LandingRules, landing_stock};
pub(crate) use temper_engine_domain_translate::{call_needs_input, is_core_read, tool_kind};

/// What the root keeps of its configuration once its children hold theirs.
#[derive(Hash, Debug)]
pub(crate) struct RootConfig {
    pub(crate) prepare_kind: Option<JobBound>,
    pub(crate) prepare_capacity: (u32, u32),
    pub(crate) turn_capacity: Option<&'static [u8]>,
    pub(crate) merge_kind: Option<JobBound>,
    pub(crate) close_kind: Option<JobBound>,
    pub(crate) finish_kind: Option<JobBound>,
    pub(crate) head_kind: Option<JobBound>,
    pub(crate) write_kind: Option<JobBound>,
    pub(crate) publish_kind: Option<JobBound>,
    pub(crate) forge_connector: u16,
    pub(crate) deployment_id: [u8; 16],
    pub(crate) tool_families: jig_domain_contract::settings::ToolFamilies,
}

/// The goal closer's attempts (temper/docs/design/protocol/configuration/engine.md).
pub const LANDING_ATTEMPTS: u8 = 3;

pub(crate) fn environment_forge(env: &Env<Limits>) -> Env<forge::Limits> {
    env.with(forge_limits(&env.limits))
}

pub(crate) const fn forge_limits(limits: &Limits) -> forge::Limits {
    forge::Limits {
        waits: limits.waits,
        authority_segments: limits.authority.segments,
        authority_segment_bytes: limits.authority.segment_bytes,
        rerun_processes: limits.rerun_processes,
        ..limits.forge
    }
}

pub(crate) fn checked_call(body: Call, limits: &Limits) -> Call {
    temper_engine_domain_translate::checked_call(body, &limits.tasks, &limits.notes)
}

pub(crate) fn relay_call(
    domain: &mut Domain,
    limits: &Limits,
    decision: &mut Decision,
    to: ReplyTo,
    answer: CallAnswer,
) {
    host_route::render(domain, limits, decision, to, answer);
}

#[cfg(test)]
pub(crate) fn connector_answer(domain: &Domain, key: crate::CallKey) -> Option<CallAnswer> {
    let payload = domain.forge.named_answer(named_call(key))?;
    Some(call_payload_answer(payload))
}

#[expect(clippy::result_large_err, reason = "a refused answer returns to its caller whole")]
pub(crate) fn keep_connector_answer(
    domain: &mut Domain,
    key: crate::CallKey,
    answer: CallAnswer,
) -> Result<Option<CallAnswer>, CallAnswer> {
    let payload = call_answer_payload(answer)?;
    match domain.forge.keep_named_answer(&domain.limits.forge, named_call(key), payload) {
        Ok(Some(payload)) => Ok(Some(call_payload_answer(payload))),
        Ok(None) => Ok(None),
        Err(payload) => Err(call_payload_answer(payload)),
    }
}
