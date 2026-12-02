//! Total vocabulary and configuration translations (jig's domain/root.md, 6).
use crate::Call;
use crate::domain::Domain;
use crate::limits::Limits;
use crate::route::host_route;
use crate::{CallAnswer, Decision};
use alloc::boxed::Box;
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
    pub(crate) ways_stock: Box<[temper_engine_domain_ways::StockWay]>,
    pub(crate) prepare_kind: Option<JobBound>,
    pub(crate) prepare_capacity: (u32, u32),
    pub(crate) turn_capacity: Option<&'static [u8]>,
    pub(crate) merge_kind: Option<JobBound>,
    pub(crate) close_kind: Option<JobBound>,
    pub(crate) finish_kind: Option<JobBound>,
    pub(crate) head_kind: Option<JobBound>,
    pub(crate) write_kind: Option<JobBound>,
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
    forge::Limits { waits: limits.waits, ..limits.forge }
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

#[cfg(test)]
mod proposal_tests {
    use super::checked_call;
    use crate::{Call, ProposedAction, Tool};
    use alloc::boxed::Box;
    use jig_domain_core_vocabulary::tasks;

    fn proposal_refusal(action: ProposedAction, reason: &[u8], limits: &crate::Limits) -> Option<tasks::Refusal> {
        let body = Call {
            completion: 1,
            position: 0,
            tool: Tool::Propose { action, reason: reason.into(), as_holder: false },
        };
        let tool = checked_call(body, limits).tool;
        if let Tool::RejectedProposal(why) = tool {
            return Some(why);
        }
        let Tool::Propose { .. } = tool else { panic!("unexpected proposal tool: {tool:?}") };
        None
    }

    fn amendment(authority: Option<tasks::Authority>, reason: &[u8]) -> ProposedAction {
        ProposedAction::Amend {
            task: 1,
            revision: 0,
            amendment: tasks::Amendment {
                name: None,
                tracked: None,
                addressed: None,
                instructions: Some(b"revised instructions".as_slice().into()),
                release: None,
                spec: None,
                wake: None,
                dependencies: None,
                authority,
                llm: None,
                reason: reason.into(),
            },
        }
    }

    #[test]
    fn an_amend_proposal_may_omit_authority() {
        let limits = crate::tests::resume_fixture::limits();
        assert_eq!(proposal_refusal(amendment(None, b"new plan"), b"please amend", &limits), None);
    }

    #[test]
    fn an_amend_proposal_rejects_malformed_named_authority() {
        let limits = crate::tests::resume_fixture::limits();
        let mut authority = tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::NONE,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: tasks::Budget { spend: 0, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        };
        assert!(tasks::valid_authority(&limits.tasks, &authority));
        assert_eq!(proposal_refusal(amendment(Some(authority.clone()), b"plan"), b"ask", &limits), None);
        authority.notes = tasks::Scopes(8);
        assert!(!tasks::valid_authority(&limits.tasks, &authority));
        assert_eq!(
            proposal_refusal(amendment(Some(authority), b"plan"), b"ask", &limits),
            Some(tasks::Refusal::AuthorityShape)
        );
    }

    #[test]
    fn an_amend_proposal_bounds_both_reasons() {
        let mut limits = crate::tests::resume_fixture::limits();
        limits.tasks.message_bytes = 4;
        assert_eq!(proposal_refusal(amendment(None, b"plan"), b"ask!", &limits), None);
        assert_eq!(proposal_refusal(amendment(None, b"plan!"), b"ask!", &limits), Some(tasks::Refusal::Read));
        assert_eq!(proposal_refusal(amendment(None, b"plan"), b"ask!!", &limits), Some(tasks::Refusal::Read));
    }
}
