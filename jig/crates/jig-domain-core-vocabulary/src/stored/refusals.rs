//! Read the refusal in a call record without changing its retained part (jig/docs/design/domain/operations.md, 5).
use super::CallPart;
use alloc::boxed::Box;
use jig_domain_contract::ops::{Refused, Why};

/// Call context that distinguishes parts carrying the same refusal facts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefusalContext {
    Direct,
    Effect,
    Tool,
    Delegation,
    Control,
    Escalation,
    Proposal,
    Message,
    Subscription,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CallRefusal {
    pub refused: Refused,
    pub context: RefusalContext,
}

impl CallPart {
    /// Move out the refusal facts with the call context used to render them.
    #[must_use]
    pub fn into_refusal(self) -> Option<CallRefusal> {
        use RefusalContext as At;
        let (why, context) = match self {
            Self::SettingsRefused(why) => (Why::Refusal(why), At::Direct),
            Self::HoldOwner { task, hold, revision, owner } => {
                (Why::HoldOwner { task, hold, revision, owner }, At::Direct)
            }
            Self::Again { task, required } => (Why::Again { task, required }, At::Direct),
            Self::Moved { task, now } => (Why::Moved { task, now }, At::Direct),
            Self::EffectDenied { answer, findings } => (Why::Denied { answer, findings }, At::Effect),
            Self::ToolDenied { answer, findings } => (Why::Denied { answer, findings }, At::Tool),
            Self::DelegationDenied { answer, findings } => (Why::Denied { answer, findings }, At::Delegation),
            Self::ControlDenied { answer } => (Why::Denied { answer, findings: Box::new([]) }, At::Control),
            Self::EffectRefused(problem) => (Why::Problem(problem), At::Effect),
            Self::EscalationRefused(problem) => (Why::Problem(problem), At::Escalation),
            Self::ProposalRefused(problem) => (Why::Problem(problem), At::Proposal),
            Self::ControlRefused(problem) => (Why::Problem(problem), At::Control),
            Self::MessageRefused(problem) => (Why::Problem(problem), At::Message),
            Self::SubscriptionRefused(problem) => (Why::Problem(problem), At::Subscription),
            Self::DelegationRefused(problem) => (Why::Problem(problem), At::Delegation),
            Self::NoteRefused(why) => (Why::Note(Box::new(why)), At::Direct),
            Self::Unavailable => (Why::Unavailable, At::Direct),
            Self::Carded { .. }
            | Self::CardRefused { .. }
            | Self::PassedUp { .. }
            | Self::Revised { .. }
            | Self::Effect { .. }
            | Self::Connector { .. }
            | Self::EscalationDecided { .. }
            | Self::Proposed { .. }
            | Self::ProposalDecided { .. }
            | Self::Controlled
            | Self::Sent { .. }
            | Self::WordsRecorded { .. }
            | Self::Introduced
            | Self::Subscribed { .. }
            | Self::Unsubscribed
            | Self::Delegated(_)
            | Self::NoteWritten { .. }
            | Self::NoteDeleted { .. }
            | Self::NoteRecalled { .. } => return None,
        };
        Some(CallRefusal { refused: Refused { at: None, why }, context })
    }
}

impl CallRefusal {
    /// Rebuild the retained part; a party's compound position is not a run fact.
    #[must_use]
    pub fn into_part(self) -> Option<CallPart> {
        use RefusalContext as At;
        if self.refused.at.is_some() {
            return None;
        }
        let context = self.context;
        Some(match self.refused.why {
            Why::Problem(problem) => match context {
                At::Effect => CallPart::EffectRefused(problem),
                At::Delegation => CallPart::DelegationRefused(problem),
                At::Control => CallPart::ControlRefused(problem),
                At::Escalation => CallPart::EscalationRefused(problem),
                At::Proposal => CallPart::ProposalRefused(problem),
                At::Message => CallPart::MessageRefused(problem),
                At::Subscription => CallPart::SubscriptionRefused(problem),
                At::Direct | At::Tool => return None,
            },
            Why::Denied { answer, findings } => match context {
                At::Effect => CallPart::EffectDenied { answer, findings },
                At::Tool => CallPart::ToolDenied { answer, findings },
                At::Delegation => CallPart::DelegationDenied { answer, findings },
                At::Control if findings.is_empty() => CallPart::ControlDenied { answer },
                At::Direct | At::Control | At::Escalation | At::Proposal | At::Message | At::Subscription => {
                    return None;
                }
            },
            Why::Refusal(why) if context == At::Direct => CallPart::SettingsRefused(why),
            Why::HoldOwner { task, hold, revision, owner } if context == At::Direct => {
                CallPart::HoldOwner { task, hold, revision, owner }
            }
            Why::Again { task, required } if context == At::Direct => CallPart::Again { task, required },
            Why::Moved { task, now } if context == At::Direct => CallPart::Moved { task, now },
            Why::Note(why) if context == At::Direct => CallPart::NoteRefused(*why),
            Why::Unavailable if context == At::Direct => CallPart::Unavailable,
            Why::Refusal(_)
            | Why::HoldOwner { .. }
            | Why::Again { .. }
            | Why::Moved { .. }
            | Why::Note(_)
            | Why::Unavailable => return None,
        })
    }
}

#[cfg(test)]
mod tests;
