//! Content-free room-refusal facts for deployment capacity
//! (client/domain/pages.md, section 7; domain/people/acts.md, section 1).
//! Permanent facts come from retained keyed answers; entrance pressure is
//! bounded live history, independent of diagnostics and replay decisions.

use crate::{ApplicationScope, Ask, AskFamily, LimitKind, Outcome, Refusal, RequestKey};
use skein_lib::Wall;

/// The refused operation's kind and existing object identity, without its payload.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CapacityAction {
    Compound,
    Create,
    Application { connector: u16 },
    Note { name: u64 },
    Service,
    Adoption,
    Roles,
    Policy,
    Pool { person: u64 },
    Escalation { task: u64 },
    Proposal { proposer: crate::Proposer, number: u64 },
    Words { task: u64 },
    Question { task: u64, question: u64 },
    Amend { task: u64 },
    Move { task: u64 },
    TakePerson { task: u64 },
    HandBackPerson { task: u64 },
    AnswerPerson { task: u64 },
    Stop { task: u64 },
    Cancel { task: u64 },
    Conclude { task: u64 },
    Release { task: u64 },
    Lift { hold: u64 },
    MarkSeen { seen: crate::Seen },
    AccountSignIn,
    AccountSignOut,
    AccountChange,
}

/// Exact entrance pressure, or a retained permanent room-limit answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CapacityCause {
    Requests { limit: u32 },
    Pending { limit: u32 },
    Waiters { limit: u32 },
    Limit { which: LimitKind },
}

/// One refusal at its actual decision wall time. The opaque request key identifies
/// the request; no words, provider identity, credential or reply right are copied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CapacityRefusal {
    pub key: RequestKey,
    pub project: Option<u32>,
    pub action: CapacityAction,
    pub at: Wall,
    pub cause: CapacityCause,
}

/// The refused operation's content-free action.
pub(crate) fn action(ask: &Ask, person: u64) -> CapacityAction {
    match ask {
        Ask::Compound { .. } => CapacityAction::Compound,
        Ask::Application { connector, .. } => CapacityAction::Application { connector: *connector },
        Ask::EditNote { name, .. } => CapacityAction::Note { name: *name },
        Ask::MakeService { .. } | Ask::ReissueService { .. } => CapacityAction::Service,
        Ask::Adopt { .. } => CapacityAction::Adoption,
        Ask::SetRoles { .. } => CapacityAction::Roles,
        Ask::ChangeSettings { .. }
        | Ask::PauseWorker { .. }
        | Ask::MoveToNewest { .. }
        | Ask::ChangePolicy { .. }
        | Ask::RemoveProject { .. }
        | Ask::SetVisibility { .. }
        | Ask::Rename { .. }
        | Ask::MakeProject { .. } => CapacityAction::Policy,
        Ask::SetPool { person, .. } => CapacityAction::Pool { person: *person },
        Ask::Restore { .. } | Ask::Create { .. } | Ask::Delegate { .. } | Ask::Propose { .. } => CapacityAction::Create,
        Ask::Withdraw { proposal, .. } => {
            CapacityAction::Proposal { proposer: crate::Proposer::Party(person), number: *proposal }
        }
        Ask::DecideEscalation { task, .. } => CapacityAction::Escalation { task: *task },
        Ask::DecideProposal { proposer, proposal, .. } => {
            CapacityAction::Proposal { proposer: *proposer, number: *proposal }
        }
        Ask::Leave { task, .. } | Ask::Talk { task, .. } | Ask::Say { task, .. } => {
            CapacityAction::Words { task: *task }
        }
        Ask::AnswerQuestion { task, question, .. } => CapacityAction::Question { task: *task, question: *question },
        Ask::Amend { task, .. } => CapacityAction::Amend { task: *task },
        Ask::Move { task, .. } => CapacityAction::Move { task: *task },
        Ask::TakePerson { task, .. } => CapacityAction::TakePerson { task: *task },
        Ask::HandBackPerson { task, .. } => CapacityAction::HandBackPerson { task: *task },
        Ask::AnswerPerson { task, .. } => CapacityAction::AnswerPerson { task: *task },
        Ask::Stop { task, .. } => CapacityAction::Stop { task: *task },
        Ask::Conclude { task, .. } => CapacityAction::Conclude { task: *task },
        Ask::Cancel { task, .. } => CapacityAction::Cancel { task: *task },
        Ask::Lift { hold, .. } => CapacityAction::Lift { hold: *hold },
        Ask::Release { task, .. } | Ask::Measure { task, .. } => CapacityAction::Release { task: *task },
        Ask::MarkSeen { seen } => CapacityAction::MarkSeen { seen: *seen },
        Ask::AccountSignIn { .. } => CapacityAction::AccountSignIn,
        Ask::AccountSignOut { .. } => CapacityAction::AccountSignOut,
        Ask::AccountChange { .. } => CapacityAction::AccountChange,
    }
}

pub(crate) fn project(ask: &Ask) -> Option<u32> {
    match ask.family() {
        AskFamily::Project(project) | AskFamily::Application(ApplicationScope::Project(project)) => Some(project),
        AskFamily::Restore
        | AskFamily::Deployment
        | AskFamily::ReissueService
        | AskFamily::Application(ApplicationScope::Deployment) => Some(crate::DEPLOYMENT),
        AskFamily::Application(ApplicationScope::Own) | AskFamily::Account | AskFamily::Lift | AskFamily::Seen => None,
    }
}

pub(crate) fn permanent(outcome: &Outcome) -> Option<CapacityCause> {
    match outcome.refusal() {
        Some(refusal) => room(refusal),
        None => None,
    }
}

fn room(refusal: &Refusal) -> Option<CapacityCause> {
    match refusal {
        Refusal::Limit { which } => match which {
            LimitKind::PlacedHolds
            | LimitKind::ProjectPlacedHolds
            | LimitKind::PartyPlacedHolds
            | LimitKind::Exemptions
            | LimitKind::SettingsProposals
            | LimitKind::Projects
            | LimitKind::Goals
            | LimitKind::ProjectLiveTasks
            | LimitKind::LiveTasks
            | LimitKind::Tree
            | LimitKind::Delegates
            | LimitKind::LiveDelegates
            | LimitKind::Holds
            | LimitKind::InboxFull
            | LimitKind::Accounts
            | LimitKind::HolderAccounts
            | LimitKind::Sources
            | LimitKind::SignIns
            | LimitKind::Notes => Some(CapacityCause::Limit { which: *which }),
            LimitKind::Operations
            | LimitKind::Words
            | LimitKind::Identity
            | LimitKind::Roles
            | LimitKind::Arithmetic
            | LimitKind::Duplicate
            | LimitKind::Empty
            | LimitKind::Batch
            | LimitKind::Depth
            | LimitKind::Subscription
            | LimitKind::Dependencies
            | LimitKind::Cycle
            | LimitKind::Spec
            | LimitKind::Contract
            | LimitKind::Authority
            | LimitKind::Inputs
            | LimitKind::Attempts
            | LimitKind::Restore
            | LimitKind::Read
            | LimitKind::Turn
            | LimitKind::HoldKind
            | LimitKind::HoldTaken
            | LimitKind::Revision
            | LimitKind::Question
            | LimitKind::Grace
            | LimitKind::Priority
            | LimitKind::Policy
            | LimitKind::Resource
            | LimitKind::Service => None,
        },
        Refusal::NotRequester { .. }
        | Refusal::Recipe { .. }
        | Refusal::Judged { .. }
        | Refusal::Forgotten { .. }
        | Refusal::Stale { .. }
        | Refusal::Full { .. }
        | Refusal::LiveTasks { .. }
        | Refusal::Circle { .. }
        | Refusal::Dependency { .. }
        | Refusal::Kept { .. }
        | Refusal::NotWellFormed { .. }
        | Refusal::Role { .. }
        | Refusal::Authority { .. }
        | Refusal::Moved { .. }
        | Refusal::Taken { .. }
        | Refusal::Unlinked { .. }
        | Refusal::QuestionAnswered { .. }
        | Refusal::Concluded { .. }
        | Refusal::Ended { .. }
        | Refusal::NotWaiting
        | Refusal::NoFurther
        | Refusal::NoTerminal
        | Refusal::LoginUnderWay
        | Refusal::NotLending
        | Refusal::NameTaken
        | Refusal::Unknown
        | Refusal::Provider
        | Refusal::ProgramNameReserved
        | Refusal::NotOffered
        | Refusal::NoEscalationHolder
        | Refusal::Llm { .. }
        | Refusal::SignInRedirect { .. }
        | Refusal::AccountMove { .. }
        | Refusal::Account { .. }
        | Refusal::KeyConflict => None,
    }
}
