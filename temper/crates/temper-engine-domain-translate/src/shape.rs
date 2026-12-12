//! Tool shape admission (temper/docs/design/domain/routing.md, 2).
use crate::{Call, EscalationDecision, MessageForm, ProposalDecision, ProposedAction, Tool};
use jig_domain_core_vocabulary::notes;
use jig_domain_core_vocabulary::tasks;

#[must_use]
pub fn checked_call(mut body: Call, limits: &tasks::Limits, notes: &notes::Limits) -> Call {
    let note_refusal = note_shape(&body.tool, notes);
    if let Some(why) = note_refusal {
        body.tool = Tool::RejectedNote(why);
    }
    if let Some(why) = call_shape(&body.tool, limits) {
        body.tool = match body.tool {
            Tool::Message { .. } | Tool::DeferHolding { .. } => Tool::RejectedMessage(why),
            Tool::Amend { .. }
            | Tool::Cancel { .. }
            | Tool::Release { .. }
            | Tool::Measure { .. }
            | Tool::DecideEscalation { .. } => Tool::RejectedControl(why),
            Tool::Propose { .. } | Tool::Decide { .. } | Tool::Withdraw { .. } => Tool::RejectedProposal(why),
            Tool::Note { .. } | Tool::NoteLines { .. } | Tool::Recall { .. } => {
                Tool::RejectedNote(notes::Refusal::Oversized)
            }
            Tool::Follow(_)
            | Tool::Finding(_)
            | Tool::Red(_)
            | Tool::Decided(_)
            | Tool::Goal { .. }
            | Tool::ReadTask { .. }
            | Tool::ReadModels { .. }
            | Tool::ReadWays { .. }
            | Tool::See { .. }
            | Tool::Document { .. }
            | Tool::Remember { .. }
            | Tool::Settings { .. }
            | Tool::ProposeSettings { .. }
            | Tool::ProposeSettingsNote { .. }
            | Tool::Start { .. }
            | Tool::Change { .. }
            | Tool::Delegate { .. }
            | Tool::MarkRead { .. }
            | Tool::Introduce { .. }
            | Tool::Subscribe { .. }
            | Tool::SubscribeForge { .. }
            | Tool::SubscribeNamedForge { .. }
            | Tool::ReadBranchFile { .. }
            | Tool::ReadNamedTests { .. }
            | Tool::ReadNamed { .. }
            | Tool::ReadForge { .. }
            | Tool::EffectForge { .. }
            | Tool::Unsubscribe { .. }
            | Tool::Rejected(_)
            | Tool::RejectedMessage(_)
            | Tool::RejectedControl(_)
            | Tool::RejectedProposal(_)
            | Tool::RejectedNote(_)
            | Tool::Unavailable => Tool::Rejected(why),
        };
    }
    body
}

fn note_shape(tool: &Tool, limits: &notes::Limits) -> Option<notes::Refusal> {
    match tool {
        Tool::Note { entry, .. } | Tool::NoteLines { entry, .. } => {
            if notes::valid_new(entry, limits) {
                None
            } else {
                Some(notes::new_refusal(entry, limits))
            }
        }
        Tool::Recall { by, .. } => (!notes::valid_recall(by, limits)).then_some(notes::Refusal::Oversized),
        Tool::Follow(_)
        | Tool::Finding(_)
        | Tool::Red(_)
        | Tool::Decided(_)
        | Tool::Goal { .. }
        | Tool::ReadTask { .. }
        | Tool::ReadModels { .. }
        | Tool::ReadWays { .. }
        | Tool::See { .. }
        | Tool::Document { .. }
        | Tool::Remember { .. }
        | Tool::Settings { .. }
        | Tool::ProposeSettings { .. }
        | Tool::ProposeSettingsNote { .. }
        | Tool::Start { .. }
        | Tool::Change { .. }
        | Tool::Delegate { .. }
        | Tool::Message { .. }
        | Tool::DeferHolding { .. }
        | Tool::MarkRead { .. }
        | Tool::Amend { .. }
        | Tool::Cancel { .. }
        | Tool::Release { .. }
        | Tool::Measure { .. }
        | Tool::Decide { .. }
        | Tool::DecideEscalation { .. }
        | Tool::Withdraw { .. }
        | Tool::Propose { .. }
        | Tool::Introduce { .. }
        | Tool::Subscribe { .. }
        | Tool::SubscribeForge { .. }
        | Tool::SubscribeNamedForge { .. }
        | Tool::ReadBranchFile { .. }
        | Tool::ReadNamedTests { .. }
        | Tool::ReadNamed { .. }
        | Tool::ReadForge { .. }
        | Tool::EffectForge { .. }
        | Tool::Unsubscribe { .. }
        | Tool::Unavailable
        | Tool::Rejected(_)
        | Tool::RejectedMessage(_)
        | Tool::RejectedControl(_)
        | Tool::RejectedProposal(_)
        | Tool::RejectedNote(_) => None,
    }
}

#[must_use]
pub fn call_needs_input(tool: &Tool) -> bool {
    call_mode(tool).0
}

#[expect(clippy::too_many_lines, reason = "one exhaustive tool-shape match keeps bounded admission together")]
fn call_shape(tool: &Tool, limits: &tasks::Limits) -> Option<tasks::Refusal> {
    match tool {
        Tool::Propose { action, reason, .. } => proposal_shape(action, reason, limits),
        Tool::Decide { decision, .. } => match decision {
            ProposalDecision::Reject { reason } if reason.len() > skein_lib::usize_of(limits.message_bytes) => {
                Some(tasks::Refusal::Read)
            }
            ProposalDecision::Accept | ProposalDecision::Reject { .. } | ProposalDecision::Pass => None,
        },
        Tool::DecideEscalation { decision, .. } => match decision {
            EscalationDecision::Reject { reason } if reason.len() > skein_lib::usize_of(limits.result_bytes) => {
                Some(tasks::Refusal::Read)
            }
            EscalationDecision::Release | EscalationDecision::Reject { .. } | EscalationDecision::Pass => None,
        },
        Tool::Follow(_)
        | Tool::Finding(_)
        | Tool::Red(_)
        | Tool::Decided(_)
        | Tool::Goal { .. }
        | Tool::ReadTask { .. }
        | Tool::ReadModels { .. }
        | Tool::ReadWays { .. }
        | Tool::See { .. }
        | Tool::Document { .. }
        | Tool::Remember { .. }
        | Tool::Settings { .. }
        | Tool::ProposeSettings { .. }
        | Tool::ProposeSettingsNote { .. }
        | Tool::Change { .. }
        | Tool::Withdraw { .. }
        | Tool::Unavailable
        | Tool::Rejected(_)
        | Tool::RejectedMessage(_)
        | Tool::RejectedControl(_)
        | Tool::RejectedProposal(_)
        | Tool::RejectedNote(_)
        | Tool::Note { .. }
        | Tool::NoteLines { .. }
        | Tool::Recall { .. }
        | Tool::MarkRead { .. }
        | Tool::Introduce { .. }
        | Tool::Subscribe { .. }
        | Tool::SubscribeForge { .. }
        | Tool::SubscribeNamedForge { .. }
        | Tool::ReadBranchFile { .. }
        | Tool::ReadNamedTests { .. }
        | Tool::ReadNamed { .. }
        | Tool::ReadForge { .. }
        | Tool::EffectForge { .. }
        | Tool::Unsubscribe { .. }
        | Tool::Release { .. }
        | Tool::Measure { .. } => None,
        Tool::Cancel { reason, .. } => {
            if reason.len() > skein_lib::usize_of(limits.result_bytes) {
                Some(tasks::Refusal::Read)
            } else {
                None
            }
        }
        Tool::Amend { amendment, .. } => {
            if amendment.reason.len() > skein_lib::usize_of(limits.message_bytes) {
                return Some(tasks::Refusal::Read);
            }
            if let Some(spec) = &amendment.spec
                && (!tasks::valid_spec(limits, spec) || !spec.inputs.is_empty())
            {
                return Some(tasks::Refusal::Spec);
            }
            if let Some(authority) = &amendment.authority
                && !tasks::valid_authority(limits, authority)
            {
                return Some(tasks::Refusal::AuthorityShape);
            }
            if let Some(dependencies) = &amendment.dependencies
                && dependencies.len() > skein_lib::usize_of(limits.dependencies)
            {
                return Some(tasks::Refusal::Dependencies);
            }
            None
        }
        // A deferral sends no inbox word. Jig checks its reason separately.
        Tool::DeferHolding { subject, .. } => (!(1..=64).contains(&subject.len())).then_some(tasks::Refusal::Read),
        Tool::Message { form: MessageForm::Defer { question, .. }, .. } => {
            (*question == 0).then_some(tasks::Refusal::Read)
        }
        Tool::Message { form, words, .. } => {
            if words.is_empty() || words.len() > skein_lib::usize_of(limits.message_bytes) {
                return Some(tasks::Refusal::Read);
            }
            if let MessageForm::Answer { question: 0 } = form {
                return Some(tasks::Refusal::Read);
            }
            None
        }
        Tool::Start { batch } => {
            (batch.is_empty() || batch.len() > skein_lib::usize_of(limits.batch)).then_some(tasks::Refusal::Batch)
        }
        Tool::Delegate { batch } => {
            if batch.len() > skein_lib::usize_of(limits.batch) {
                return Some(tasks::Refusal::Batch);
            }
            for member in batch {
                if !tasks::valid_spec(limits, &member.spec) {
                    return Some(tasks::Refusal::Spec);
                }
                if !tasks::valid_contract(limits, &member.contract) {
                    return Some(tasks::Refusal::Contract);
                }
                if !tasks::valid_authority(limits, &member.authority) {
                    return Some(tasks::Refusal::AuthorityShape);
                }
                if member.dependencies.len() > skein_lib::usize_of(limits.dependencies) {
                    return Some(tasks::Refusal::Dependencies);
                }
            }
            None
        }
    }
}

fn proposal_shape(action: &ProposedAction, reason: &[u8], limits: &tasks::Limits) -> Option<tasks::Refusal> {
    if reason.len() > skein_lib::usize_of(limits.message_bytes) {
        return Some(tasks::Refusal::Read);
    }
    match action {
        ProposedAction::Batch(batch) => {
            if batch.is_empty() || batch.len() > skein_lib::usize_of(limits.batch) {
                return Some(tasks::Refusal::Batch);
            }
            for member in batch {
                if !tasks::valid_spec(limits, &member.spec) || !member.spec.inputs.is_empty() {
                    return Some(tasks::Refusal::Spec);
                }
                if !tasks::valid_contract(limits, &member.contract)
                    || !tasks::valid_authority(limits, &member.authority)
                    || member.dependencies.len() > skein_lib::usize_of(limits.dependencies)
                {
                    return Some(tasks::Refusal::AuthorityShape);
                }
            }
            None
        }
        ProposedAction::Amend { amendment, .. } => {
            if amendment.reason.len() > skein_lib::usize_of(limits.message_bytes) {
                Some(tasks::Refusal::Read)
            } else if match &amendment.authority {
                Some(authority) => !tasks::valid_authority(limits, authority),
                None => false,
            } {
                Some(tasks::Refusal::AuthorityShape)
            } else {
                None
            }
        }
        ProposedAction::Widen { authority, .. } => {
            if tasks::valid_authority(limits, authority) {
                None
            } else {
                Some(tasks::Refusal::AuthorityShape)
            }
        }
        ProposedAction::Effect { .. } | ProposedAction::Release { .. } => None,
    }
}

#[must_use]
pub fn tool_kind(tool: &Tool) -> Option<jig_domain_core::ToolKind> {
    Some(match tool {
        Tool::See { .. } | Tool::Document { .. } | Tool::Remember { .. } => jig_domain_core::ToolKind::Ask,
        Tool::Settings { .. } | Tool::ProposeSettings { .. } | Tool::ProposeSettingsNote { .. } => {
            jig_domain_core::ToolKind::Settings
        }
        Tool::Follow(_)
        | Tool::Finding(_)
        | Tool::Red(_)
        | Tool::Goal { .. }
        | Tool::Start { .. }
        | Tool::Change { .. }
        | Tool::Delegate { .. } => jig_domain_core::ToolKind::Delegate,
        Tool::MarkRead { .. } => jig_domain_core::ToolKind::MarkRead,
        Tool::Message { target, form: MessageForm::Answer { question }, .. } => {
            jig_domain_core::ToolKind::AnswerQuestion { target: *target, question: *question }
        }
        Tool::DeferHolding { .. } => jig_domain_core::ToolKind::DeferHolding,
        Tool::Message { target, form: MessageForm::Defer { question, .. }, .. } => {
            jig_domain_core::ToolKind::DeferQuestion { target: *target, question: *question }
        }
        Tool::Message { target, form: MessageForm::Words | MessageForm::Question, .. } => {
            jig_domain_core::ToolKind::Message { target: *target }
        }
        Tool::Introduce { left, .. } => jig_domain_core::ToolKind::Message { target: *left },
        Tool::Decided(_) | Tool::Amend { .. } | Tool::Cancel { .. } | Tool::Release { .. } | Tool::Measure { .. } => {
            jig_domain_core::ToolKind::Control
        }
        Tool::Decide { .. } | Tool::Withdraw { .. } | Tool::DecideEscalation { .. } => {
            jig_domain_core::ToolKind::Decide
        }
        Tool::Propose { .. } => jig_domain_core::ToolKind::Propose,
        Tool::Subscribe { .. }
        | Tool::SubscribeForge { .. }
        | Tool::SubscribeNamedForge { .. }
        | Tool::Unsubscribe { .. } => jig_domain_core::ToolKind::Subscribe,
        Tool::EffectForge { .. } => jig_domain_core::ToolKind::Effect,
        Tool::Note { entry, .. } | Tool::NoteLines { entry, .. } => {
            jig_domain_core::ToolKind::Note { scope: entry.scope.clone() }
        }
        Tool::Recall { by, .. } => jig_domain_core::ToolKind::Recall { by: by.clone() },
        Tool::ReadTask { .. }
        | Tool::ReadWays { .. }
        | Tool::ReadBranchFile { .. }
        | Tool::ReadNamedTests { .. }
        | Tool::ReadNamed { .. }
        | Tool::ReadForge { .. } => jig_domain_core::ToolKind::Read,
        Tool::ReadModels { .. }
        | Tool::Unavailable
        | Tool::Rejected(_)
        | Tool::RejectedMessage(_)
        | Tool::RejectedControl(_)
        | Tool::RejectedProposal(_)
        | Tool::RejectedNote(_) => return None,
    })
}

#[must_use]
pub fn is_core_read(tool: &Tool) -> bool {
    call_mode(tool).1
}

fn call_mode(tool: &Tool) -> (bool, bool) {
    match tool {
        Tool::Follow(call) => match call {
            crate::FollowCall::List | crate::FollowCall::Show { .. } => (false, true),
            crate::FollowCall::Act { .. } => (false, false),
        },
        Tool::Red(call) => match call {
            crate::RedCall::List => (false, true),
            crate::RedCall::Record { .. } | crate::RedCall::End { .. } => (false, false),
        },
        Tool::Finding(call) => match call {
            crate::FindingCall::List { .. } | crate::FindingCall::Show { .. } => (false, true),
            crate::FindingCall::File { .. }
            | crate::FindingCall::Hand { .. }
            | crate::FindingCall::Return { .. }
            | crate::FindingCall::Triage { .. }
            | crate::FindingCall::Defer { .. } => (false, false),
        },
        Tool::ReadTask { .. }
        | Tool::ReadModels { .. }
        | Tool::ReadWays { .. }
        | Tool::See { .. }
        | Tool::Settings { .. } => (false, true),
        Tool::Goal { agree, .. } => (*agree, false),
        Tool::Delegate { batch } => {
            for member in batch {
                if !member.spec.inputs.is_empty() {
                    return (true, false);
                }
            }
            (false, false)
        }
        Tool::Document { .. }
        | Tool::Remember { .. }
        | Tool::ProposeSettings { .. }
        | Tool::ProposeSettingsNote { .. }
        | Tool::Decided(_)
        | Tool::Note { .. }
        | Tool::NoteLines { .. }
        | Tool::Recall { .. }
        | Tool::EffectForge { .. }
        | Tool::ReadBranchFile { .. }
        | Tool::ReadNamedTests { .. }
        | Tool::ReadNamed { .. }
        | Tool::ReadForge { .. }
        | Tool::Propose { .. }
        | Tool::Decide { .. }
        | Tool::Withdraw { .. }
        | Tool::DecideEscalation { .. }
        | Tool::Start { .. }
        | Tool::Change { .. }
        | Tool::Amend { .. }
        | Tool::Cancel { .. }
        | Tool::Release { .. }
        | Tool::Measure { .. }
        | Tool::Message { .. }
        | Tool::DeferHolding { .. }
        | Tool::MarkRead { .. }
        | Tool::Introduce { .. }
        | Tool::Subscribe { .. }
        | Tool::SubscribeForge { .. }
        | Tool::SubscribeNamedForge { .. }
        | Tool::Unsubscribe { .. }
        | Tool::Rejected(_)
        | Tool::RejectedMessage(_)
        | Tool::RejectedControl(_)
        | Tool::RejectedProposal(_)
        | Tool::RejectedNote(_)
        | Tool::Unavailable => (false, false),
    }
}

#[cfg(test)]
mod proposal_tests {
    use super::{checked_call, tasks};
    use crate::tests::{note_limits, task_limits};
    use crate::{Call, ProposedAction, Tool};
    use alloc::boxed::Box;

    fn proposal_refusal(action: ProposedAction, reason: &[u8], limits: &tasks::Limits) -> Option<tasks::Refusal> {
        let body = Call {
            completion: 1,
            position: 0,
            tool: Tool::Propose { action, reason: reason.into(), as_holder: false },
        };
        let tool = checked_call(body, limits, &note_limits()).tool;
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
                wake_mark: None,
                cadence: None,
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
        let limits = task_limits();
        assert_eq!(proposal_refusal(amendment(None, b"new plan"), b"please amend", &limits), None);
    }

    #[test]
    fn an_amend_proposal_rejects_malformed_named_authority() {
        let limits = task_limits();
        let mut authority = tasks::Authority {
            tools: tasks::Tools(0),
            models: tasks::Models::NONE,
            grants: Box::new([]),
            delegation: tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
            budget: tasks::Budget { spend: 0, deadline: None },
            notes: tasks::Scopes(0),
            note_resources: Box::new([]),
        };
        assert!(tasks::valid_authority(&limits, &authority));
        assert_eq!(proposal_refusal(amendment(Some(authority.clone()), b"plan"), b"ask", &limits), None);
        authority.notes = tasks::Scopes(8);
        assert!(!tasks::valid_authority(&limits, &authority));
        assert_eq!(
            proposal_refusal(amendment(Some(authority), b"plan"), b"ask", &limits),
            Some(tasks::Refusal::AuthorityShape)
        );
    }

    #[test]
    fn an_amend_proposal_bounds_both_reasons() {
        let mut limits = task_limits();
        limits.message_bytes = 4;
        assert_eq!(proposal_refusal(amendment(None, b"plan"), b"ask!", &limits), None);
        assert_eq!(proposal_refusal(amendment(None, b"plan!"), b"ask!", &limits), Some(tasks::Refusal::Read));
        assert_eq!(proposal_refusal(amendment(None, b"plan"), b"ask!!", &limits), Some(tasks::Refusal::Read));
    }
}
