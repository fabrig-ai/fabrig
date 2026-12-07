//! Content-free room-refusal facts for deployment capacity
//! (client/domain/pages.md, section 7; domain/people/acts.md, section 1).
//! Permanent facts come from retained keyed answers; entrance pressure is
//! bounded live history, independent of diagnostics and replay decisions.

use crate::{ApplicationScope, LimitKind, Outcome, PartyIntent, Refusal, RequestKey};
use jig_domain_contract::ops::{MessageKind, Op};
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
pub(crate) fn action(intent: &PartyIntent, person: u64) -> CapacityAction {
    let Some(op) = intent.single() else { return CapacityAction::Compound };
    match op {
        Op::Application { connector, .. } => CapacityAction::Application { connector: *connector },
        Op::EditNote { name, .. } => CapacityAction::Note { name: *name },
        Op::MakeService { .. } | Op::ReissueService { .. } => CapacityAction::Service,
        Op::Adopt { .. } => CapacityAction::Adoption,
        Op::SetRoles { .. } => CapacityAction::Roles,
        Op::ChangeSettings { .. }
        | Op::PauseWorker { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::ChangePolicy { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::Rename { .. }
        | Op::MakeProject { .. } => CapacityAction::Policy,
        Op::SetPool { person, .. } => CapacityAction::Pool { person: *person },
        Op::Restore { .. } | Op::Create { .. } | Op::Delegate { .. } | Op::Propose { .. } => CapacityAction::Create,
        Op::Withdraw { proposal, .. } => {
            CapacityAction::Proposal { proposer: crate::Proposer::Party(person), number: *proposal }
        }
        Op::DecideEscalation { task, .. } => CapacityAction::Escalation { task: *task },
        Op::DecideProposal { proposer, proposal, .. } => {
            CapacityAction::Proposal { proposer: *proposer, number: *proposal }
        }
        Op::Leave { task, .. } | Op::Talk { task, .. } | Op::Message { task, kind: MessageKind::Words, .. } => {
            CapacityAction::Words { task: *task }
        }
        Op::Message { task, kind: MessageKind::Answer { question }, .. } => {
            CapacityAction::Question { task: *task, question: *question }
        }
        Op::Amend { task, .. } => CapacityAction::Amend { task: *task },
        Op::Move { task, .. } => CapacityAction::Move { task: *task },
        Op::TakePerson { task, .. } => CapacityAction::TakePerson { task: *task },
        Op::HandBackPerson { task, .. } => CapacityAction::HandBackPerson { task: *task },
        Op::AnswerPerson { task, .. } => CapacityAction::AnswerPerson { task: *task },
        Op::Stop { task, .. } => CapacityAction::Stop { task: *task },
        Op::Conclude { task, .. } => CapacityAction::Conclude { task: *task },
        Op::Cancel { task, .. } => CapacityAction::Cancel { task: *task },
        Op::Lift { hold, .. } => CapacityAction::Lift { hold: *hold },
        Op::Release { task, .. } | Op::Measure { task, .. } => CapacityAction::Release { task: *task },
        Op::Seen { seen } => CapacityAction::MarkSeen { seen: *seen },
        Op::AccountSignIn { .. } => CapacityAction::AccountSignIn,
        Op::AccountSignOut { .. } => CapacityAction::AccountSignOut,
        Op::AccountChange { .. } => CapacityAction::AccountChange,
        Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Introduce { .. }
        | Op::MarkRead { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => unreachable!("only admitted party forms can take room"),
    }
}

pub(crate) fn project(intent: &PartyIntent) -> Option<u32> {
    match intent.scope {
        ApplicationScope::Project(project) => Some(project),
        ApplicationScope::Deployment => Some(crate::DEPLOYMENT),
        ApplicationScope::Own => None,
    }
}

pub(crate) fn permanent(outcome: &Outcome) -> Option<CapacityCause> {
    match outcome.party_refusal() {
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
        | Refusal::NotAPerson { .. }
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
