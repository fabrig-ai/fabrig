//! Total vocabulary and configuration translations (jig's domain/root.md, 6).
use crate::Call;
use crate::domain::Domain;
use crate::limits::Limits;
use crate::route::host_route;
use crate::{CallAnswer, Decision};
use skein_lib::{Env, ReplyTo};
use temper_engine_domain_forge as forge;
use temper_engine_domain_translate::calls::{call_answer_payload, call_payload_answer};
pub(crate) use temper_engine_domain_translate::calls::{core_call, named_call};
pub use temper_engine_domain_translate::configuration::{Config, forge_declaration};
pub use temper_engine_domain_translate::landing_policy::{LandingRules, landing_stock};
pub(crate) use temper_engine_domain_translate::{call_needs_input, is_core_read, tool_kind};

pub(crate) use temper_engine_domain_settings::startup::{RootConfig, forge_limits};

/// The goal closer's attempts (temper/docs/design/protocol/configuration/engine.md).
pub const LANDING_ATTEMPTS: u8 = 3;

pub(crate) fn environment_forge(env: &Env<Limits>) -> Env<forge::Limits> {
    env.with(forge_limits(&env.limits))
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
