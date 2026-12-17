//! Facts read from delivered documents (client/domain/client/helpers.md;
//! client/domain/contract/documents.md, 3–4).
use crate::contract::{
    ActKind, Admission, Chip, ChipDetails, ChipPhase, ChipPhaseFacts, ChipWork, Effect, HeldRole, HoldCategory, Me,
    Offered, RetryNotice, RunStage, TaskRunWait, TaskSourceState, TaskWaitWhy, WaitedFor, WaitsOn, Whom,
};
use alloc::boxed::Box;
use skein_lib::Wall;

/// What a run that can't start waits for (client/domain/client/helpers.md, 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunWaitKind {
    Account,
    Credential,
    Host,
    Worker { worker: u32, until: Wall },
}

/// A chat's status, in the precedence of client/domain/client/helpers.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatStatus {
    Starting,
    RunWaiting(RunWaitKind),
    HostRefused(crate::contract::TaskWaitRefused),
    Writing,
    Tool { tool: Box<[u8]>, since: Wall },
    Working { since: Wall },
    WaitingForYou { kind: WaitedFor, entries: u32 },
    WaitingFor(Whom),
    Parked,
    Retrying { until: Wall, notice: Option<RetryNotice> },
    Held(HoldCategory),
    Closing,
    Ended { at: Wall },
}

/// Read the same facts for a task query's line and a task's page.
#[must_use]
pub fn chat_status(
    chip: &Chip,
    waits_on: &WaitsOn,
    run_wait: Option<&TaskRunWait>,
    project: u32,
    me: &Me,
) -> ChatStatus {
    let ChipPhaseFacts { phase, details } = chip.details.as_ref();
    match phase {
        ChipPhase::Held { reason, .. } => ChatStatus::Held(*reason),
        ChipPhase::Closing(_) => ChatStatus::Closing,
        ChipPhase::Ended => ChatStatus::Ended { at: details.ended_at.unwrap_or(details.phase_since) },
        ChipPhase::Active(stage) => {
            if let Some(waiting) = waiting(waits_on, project, me) {
                return waiting;
            }
            let unplaced = match stage {
                RunStage::Due | RunStage::Preparing => true,
                RunStage::Idle | RunStage::Claimed { .. } | RunStage::Running { .. } | RunStage::BackingOff { .. } => {
                    false
                }
            };
            if unplaced && let Some(wait) = run_wait {
                return run_wait_status(wait);
            }
            active(*stage, details)
        }
        ChipPhase::Waiting { .. } | ChipPhase::Person { .. } => ChatStatus::Starting,
    }
}

fn run_wait_status(wait: &TaskRunWait) -> ChatStatus {
    match wait {
        TaskRunWait::Refused(why) => ChatStatus::HostRefused(*why),
        TaskRunWait::Credential => ChatStatus::RunWaiting(RunWaitKind::Credential),
        TaskRunWait::Host => ChatStatus::RunWaiting(RunWaitKind::Host),
        TaskRunWait::Worker { worker, until } => {
            ChatStatus::RunWaiting(RunWaitKind::Worker { worker: *worker, until: *until })
        }
        TaskRunWait::Account { why, .. } => match why {
            TaskWaitWhy::Refreshing => ChatStatus::Starting,
            TaskWaitWhy::Source(source) => match source {
                TaskSourceState::Asking | TaskSourceState::Granted => ChatStatus::Starting,
                TaskSourceState::Later { .. }
                | TaskSourceState::Limited { .. }
                | TaskSourceState::Refused
                | TaskSourceState::NeedsSignIn
                | TaskSourceState::Misconfigured
                | TaskSourceState::Unloaded { .. }
                | TaskSourceState::Cancelled
                | TaskSourceState::Closing
                | TaskSourceState::Moving => ChatStatus::RunWaiting(RunWaitKind::Account),
            },
            TaskWaitWhy::Host | TaskWaitWhy::Empty | TaskWaitWhy::Invalid(_) | TaskWaitWhy::Untooled { .. } => {
                ChatStatus::RunWaiting(RunWaitKind::Account)
            }
        },
    }
}

fn active(stage: RunStage, details: &ChipDetails) -> ChatStatus {
    match stage {
        RunStage::BackingOff { until } => ChatStatus::Retrying { until, notice: details.retry.clone() },
        RunStage::Idle => ChatStatus::Parked,
        RunStage::Due | RunStage::Preparing => ChatStatus::Starting,
        RunStage::Claimed { .. } | RunStage::Running { .. } => match &details.observation {
            Some(observation) => match &observation.work {
                ChipWork::Preparing | ChipWork::Starting => ChatStatus::Starting,
                ChipWork::Writing => ChatStatus::Writing,
                ChipWork::Tool { tool, .. } => ChatStatus::Tool { tool: tool.clone(), since: observation.since },
                ChipWork::Waiting => ChatStatus::Parked,
                ChipWork::Active | ChipWork::Ending => ChatStatus::Working { since: observation.since },
            },
            None => match stage {
                RunStage::Claimed { .. } => ChatStatus::Starting,
                RunStage::Running { .. } => ChatStatus::Working { since: details.phase_since },
                RunStage::Idle | RunStage::Due | RunStage::Preparing | RunStage::BackingOff { .. } => {
                    unreachable!("only placed stages read observations")
                }
            },
        },
    }
}
fn waiting(waits_on: &WaitsOn, project: u32, me: &Me) -> Option<ChatStatus> {
    match waits_on {
        WaitsOn::Party { whom, kind, entries, .. } => {
            if reader(*whom, project, me) {
                Some(ChatStatus::WaitingForYou { kind: *kind, entries: *entries })
            } else {
                Some(ChatStatus::WaitingFor(*whom))
            }
        }
        WaitsOn::Dependencies { .. } => Some(ChatStatus::Parked),
        WaitsOn::Question { .. } | WaitsOn::Delegates | WaitsOn::News | WaitsOn::Nothing => None,
    }
}
fn reader(whom: Whom, project: u32, me: &Me) -> bool {
    match whom {
        Whom::Person(person) => person == me.party.number,
        Whom::Role { project: held_project, role } => {
            if held_project != project {
                return false;
            }
            for held in &me.projects {
                let number = match held.role {
                    HeldRole::Owner => 0,
                    HeldRole::Maintainer => 1,
                    HeldRole::Member => 2,
                    HeldRole::Observer => 3,
                    HeldRole::Policy { role } => role,
                };
                if held.project == project && number == role {
                    return true;
                }
            }
            false
        }
    }
}
/// The consequence supplied with this act, if it was offered with one.
#[must_use]
pub fn effect(offers: &[Offered], act: ActKind) -> Option<&Effect> {
    for offered in offers {
        if offered.act == act {
            return offered.effect.as_ref();
        }
    }
    None
}
/// The engine's admission, without inferring any permission.
#[must_use]
pub fn offer(offers: &[Offered], act: ActKind) -> Option<&Admission> {
    for offered in offers {
        if offered.act == act {
            return Some(&offered.admission);
        }
    }
    None
}
/// Dangerous acts, which a presentation that confirms marks so (client/domain/client/helpers.md).
#[must_use]
pub const fn dangerous(act: ActKind) -> bool {
    match act {
        ActKind::Cancel | ActKind::Reject | ActKind::DeleteNote | ActKind::RemoveProject => true,
        ActKind::Talk
        | ActKind::Leave
        | ActKind::Message
        | ActKind::Answer
        | ActKind::Take
        | ActKind::HandBack
        | ActKind::Accept
        | ActKind::PassUp
        | ActKind::Release
        | ActKind::LeaveHeld
        | ActKind::Amend
        | ActKind::Stop
        | ActKind::Move
        | ActKind::Reorder
        | ActKind::Seen
        | ActKind::EditNote
        | ActKind::Adopt
        | ActKind::Rename
        | ActKind::ChangePolicy
        | ActKind::SetRoles
        | ActKind::MakeService
        | ActKind::SetPool
        | ActKind::Withdraw => false,
    }
}

/// Facts a deciding act must show, read only from its delivered document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecisionFacts {
    pub dangerous: bool,
    pub effect: Option<Effect>,
    pub funding: skein_lib::List<crate::contract::FundingOffer>,
}
/// Read decision facts; a missing document still carries the act's danger.
#[must_use]
pub fn decision(document: Option<&crate::contract::ReadValue>, act: ActKind) -> DecisionFacts {
    use crate::contract::ReadValue;
    let mut value =
        DecisionFacts { dangerous: dangerous(act), effect: None, funding: skein_lib::List::with_capacity(0) };
    if let Some(document) = document {
        if let Some(offers) = decision_offers(document) {
            value.effect = effect(offers.as_slice(), act).copied();
        }
        if act == ActKind::Accept {
            match document {
                ReadValue::Proposal(proposal) => value.funding.clone_from(&proposal.funding),
                ReadValue::Task(_)
                | ReadValue::Escalation(_)
                | ReadValue::PersonTask(_)
                | ReadValue::Me(_)
                | ReadValue::TaskText(_)
                | ReadValue::Tasks(_)
                | ReadValue::Waits(_)
                | ReadValue::Processes(_)
                | ReadValue::Output(_)
                | ReadValue::Ended(_)
                | ReadValue::Words(_)
                | ReadValue::Question(_)
                | ReadValue::Result(_)
                | ReadValue::History(_)
                | ReadValue::Timeline(_)
                | ReadValue::Activity(_)
                | ReadValue::Turn(_)
                | ReadValue::Inbox(_)
                | ReadValue::Notes(_)
                | ReadValue::EndedPage(_)
                | ReadValue::Spend(_)
                | ReadValue::Project(_)
                | ReadValue::Settings(_)
                | ReadValue::Setting(_)
                | ReadValue::Revision(_)
                | ReadValue::Revisions(_)
                | ReadValue::Deployment(_) => {}
            }
        }
    }
    value
}
fn decision_offers(value: &crate::contract::ReadValue) -> Option<&skein_lib::List<Offered>> {
    use crate::contract::ReadValue;
    match value {
        ReadValue::Task(value) => Some(&value.acts),
        ReadValue::Escalation(value) => Some(&value.acts),
        ReadValue::PersonTask(value) => Some(&value.acts),
        ReadValue::Proposal(value) => Some(&value.acts),
        ReadValue::Me(_)
        | ReadValue::TaskText(_)
        | ReadValue::Tasks(_)
        | ReadValue::Waits(_)
        | ReadValue::Processes(_)
        | ReadValue::Output(_)
        | ReadValue::Ended(_)
        | ReadValue::Words(_)
        | ReadValue::Question(_)
        | ReadValue::Result(_)
        | ReadValue::History(_)
        | ReadValue::Timeline(_)
        | ReadValue::Activity(_)
        | ReadValue::Turn(_)
        | ReadValue::Inbox(_)
        | ReadValue::Notes(_)
        | ReadValue::EndedPage(_)
        | ReadValue::Spend(_)
        | ReadValue::Project(_)
        | ReadValue::Settings(_)
        | ReadValue::Setting(_)
        | ReadValue::Revision(_)
        | ReadValue::Revisions(_)
        | ReadValue::Deployment(_) => None,
    }
}
