//! Durable forge calls at the connector port (temper/docs/design/domain/root-translation.md, 1).
use alloc::boxed::Box;
use temper_engine_domain_forge as forge;
use temper_engine_domain_store::{CallAnswer, CallKey, FindingToolAnswer, FollowToolAnswer, RedToolAnswer};

/// The forge's name for a call keyed by the core.
#[must_use]
pub const fn named_call(key: CallKey) -> forge::NamedCall {
    forge::NamedCall { task: key.task, attempt: key.attempt, completion: key.completion, position: key.position }
}

/// The core call that owns a named forge answer.
#[must_use]
pub const fn core_call(key: forge::NamedCall) -> CallKey {
    CallKey { task: key.task, attempt: key.attempt, completion: key.completion, position: key.position }
}

/// Render the connector's kept payload as a host call answer.
#[must_use]
pub fn call_payload_answer(payload: forge::CallPayload) -> CallAnswer {
    match payload {
        forge::CallPayload::Follow { follow, refusal } => {
            CallAnswer::Follow(Box::new(FollowToolAnswer::Write { follow, refusal }))
        }
        forge::CallPayload::Red(reply) => CallAnswer::Red(Box::new(RedToolAnswer::Write(*reply))),
        forge::CallPayload::Finding(reply) => CallAnswer::Finding(Box::new(FindingToolAnswer::Write(*reply))),
        forge::CallPayload::Decided { took, reach, feedback } => CallAnswer::Decided { took, reach, feedback },
        forge::CallPayload::Effect { entry, deadline, outcome } => CallAnswer::ForgeEffect { entry, deadline, outcome },
        forge::CallPayload::Refused(error) => CallAnswer::ForgeEffectRefused(error),
        forge::CallPayload::Read(answer) => CallAnswer::ForgeRead(answer),
    }
}

/// Take a payload the forge keeps; return other host answers unchanged.
#[expect(clippy::result_large_err, reason = "an answer outside the connector's payload returns whole")]
pub fn call_answer_payload(answer: CallAnswer) -> Result<forge::CallPayload, CallAnswer> {
    let payload = match answer {
        CallAnswer::Follow(answer) => match *answer {
            FollowToolAnswer::Write { follow, refusal } => forge::CallPayload::Follow { follow, refusal },
            FollowToolAnswer::List(_) | FollowToolAnswer::Show { .. } => {
                unreachable!("follow reads are not recorded")
            }
        },
        CallAnswer::Red(answer) => match *answer {
            RedToolAnswer::Write(reply) => forge::CallPayload::Red(Box::new(reply)),
            RedToolAnswer::List { .. } | RedToolAnswer::NoGoal { .. } => {
                unreachable!("red reads are not recorded")
            }
        },
        CallAnswer::Finding(answer) => match *answer {
            FindingToolAnswer::Write(reply) => forge::CallPayload::Finding(Box::new(reply)),
            FindingToolAnswer::List(_) | FindingToolAnswer::Show { .. } => {
                unreachable!("finding reads are not recorded")
            }
        },
        CallAnswer::Decided { took, reach, feedback } => forge::CallPayload::Decided { took, reach, feedback },
        CallAnswer::ForgeEffect { entry, deadline, outcome } => forge::CallPayload::Effect { entry, deadline, outcome },
        CallAnswer::ForgeEffectRefused(error) => forge::CallPayload::Refused(error),
        CallAnswer::ForgeRead(answer) => forge::CallPayload::Read(answer),
        answer @ (CallAnswer::TaskRead(..)
        | CallAnswer::ModelRead(_)
        | CallAnswer::ForgeEffectDenied { .. }
        | CallAnswer::ToolDenied { .. }
        | CallAnswer::EscalationDecided { .. }
        | CallAnswer::EscalationRefused(_)
        | CallAnswer::Proposed { .. }
        | CallAnswer::ProposalDecided { .. }
        | CallAnswer::ProposalRefused(_)
        | CallAnswer::Again { .. }
        | CallAnswer::PassedUp { .. }
        | CallAnswer::Revised { .. }
        | CallAnswer::Amended { .. }
        | CallAnswer::Moved { .. }
        | CallAnswer::Controlled
        | CallAnswer::EffectRefused(_)
        | CallAnswer::ControlRefused(_)
        | CallAnswer::ControlDenied { .. }
        | CallAnswer::Sent { .. }
        | CallAnswer::Introduced
        | CallAnswer::MessageRefused(_)
        | CallAnswer::Subscribed { .. }
        | CallAnswer::Unsubscribed
        | CallAnswer::ForgeSubscriptionRefused { .. }
        | CallAnswer::SubscriptionRefused(_)
        | CallAnswer::Delegated(_)
        | CallAnswer::DelegationDenied { .. }
        | CallAnswer::ReadRepositoryRefused { .. }
        | CallAnswer::ReadNamedTests { .. }
        | CallAnswer::SubscriptionRepositoryRefused { .. }
        | CallAnswer::ChangeRefused { .. }
        | CallAnswer::DelegationRefused(_)
        | CallAnswer::WordsRecorded { .. }
        | CallAnswer::NoteWritten { .. }
        | CallAnswer::NoteDeleted { .. }
        | CallAnswer::NoteRecalled { .. }
        | CallAnswer::Parts(_)
        | CallAnswer::OutboxFull { .. }
        | CallAnswer::Document(_)
        | CallAnswer::Remember(_)
        | CallAnswer::NoteRefused(_)
        | CallAnswer::SettingsRefused(_)
        | CallAnswer::HoldOwner { .. }
        | CallAnswer::Unavailable) => return Err(answer),
    };
    Ok(payload)
}
