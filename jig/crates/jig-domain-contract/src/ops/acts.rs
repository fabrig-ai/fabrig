//! The actor, scope and operations of one decision (jig/docs/design/domain/operations.md, 1–3).

use super::{Amendment, CallKey, DeferUntil, MessageKind, ProposalAction, SubscriptionKind, notes, party};
use crate::{Connector, lifecycle::Adoption, procedures::Delegate, requests::ApplicationScope};
use alloc::boxed::Box;
use jig_domain_link::PauseMode;
use skein_lib::{Duration, List, ReplyTo};

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Act {
    pub by: Actor,
    pub scope: ApplicationScope,
    pub ops: List<Op>,
    /// An explicitly grouped party request, even when it has only one operation.
    pub compound: bool,
}

impl Act {
    /// An act with exactly one operation.
    #[must_use]
    pub fn one(by: Actor, scope: ApplicationScope, op: Op) -> Self {
        let mut ops = List::with_capacity(1);
        ops.push(op).expect("room for the one operation");
        Self { by, scope, ops, compound: false }
    }
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Actor {
    /// A connector is answered under its key; an application provides its reply address.
    Deployment { connector: Connector, key: [u8; 16], reply: Option<ReplyTo> },
    /// A party acts through its sign-in, under its client's request key.
    Party { sign_in: u64, key: [u8; 16], reply: ReplyTo },
    /// A tool call's key and the reply address given to the call.
    Run { call: CallKey, reply: ReplyTo },
    /// A connector acts by the due step of its procedure task.
    Procedure { task: u64, step: u64 },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "a proposal stays inline, as `Act` carries keyed operations whole, and is priced by size_of"
)]
pub enum Op {
    Create {
        batch: Batch,
    },
    Delegate {
        task: u64,
        batch: Box<[party::Member]>,
    },
    Conclude {
        task: u64,
    },
    /// Defer a held question without sending its asker a word.
    DeferHolding {
        subject: Box<[u8]>,
        until: DeferUntil,
        words: Box<[u8]>,
    },
    Defer {
        task: u64,
        question: u64,
        until: DeferUntil,
        words: Box<[u8]>,
    },
    Message {
        task: u64,
        kind: MessageKind,
        words: Box<[u8]>,
    },
    /// Procedure only: ask about a question at this step task's current holding.
    AskAbove {
        task: u64,
        words: Box<[u8]>,
        asker: u64,
        question: u64,
    },
    Talk {
        task: u64,
        words: Box<[u8]>,
    },
    Leave {
        task: u64,
    },
    Introduce {
        left: u64,
        right: u64,
    },
    Amend {
        task: u64,
        revision: u64,
        change: Amending,
    },
    Cancel {
        task: u64,
        reason: Box<[u8]>,
        grace: Option<Duration>,
    },
    Release {
        task: u64,
        revision: u64,
        again: Option<bool>,
    },
    Measure {
        task: u64,
        revision: u64,
    },
    Stop {
        task: u64,
        reason: Box<[u8]>,
    },
    Move {
        task: u64,
        reason: Box<[u8]>,
    },
    SetBudgets {
        budgets: crate::settings::Budgets,
    },
    MoveToNewest {
        revision: u32,
    },
    Lift {
        hold: u64,
        revision: u64,
        with_tasks: bool,
    },
    MarkRead {
        messages: Box<[u64]>,
    },
    Seen {
        seen: party::Seen,
    },
    PauseWorker {
        worker: u32,
        mode: PauseMode,
    },
    Propose {
        proposed: Proposed,
        reason: Box<[u8]>,
        as_holder: bool,
    },
    Withdraw {
        proposal: u64,
    },
    DecideProposal {
        proposer: party::Proposer,
        proposal: u64,
        decision: party::ProposalDecision,
        running: Option<party::Running>,
    },
    DecideEscalation {
        task: u64,
        revision: u64,
        decision: party::EscalationDecision,
    },
    TakePerson {
        task: u64,
    },
    HandBackPerson {
        task: u64,
    },
    AnswerPerson {
        task: u64,
        revision: u64,
        result: party::PersonResult,
    },
    Subscribe {
        kind: SubscriptionKind,
    },
    Unsubscribe {
        subscription: u64,
    },
    Note {
        entry: notes::New,
        headline: Option<Box<[u8]>>,
        recalled: Option<u32>,
        records: Box<[u64]>,
    },
    NoteLines {
        entry: notes::New,
        headline: Option<Box<[u8]>>,
        recalled: u32,
        range: notes::LineRange,
        records: Box<[u64]>,
    },
    EditNote {
        name: u64,
        place: Box<NotePlace>,
        change: Box<party::NoteChange>,
    },
    ChangeSettings {
        against: u32,
        digest: [u8; 32],
        projects: Box<[u32]>,
    },
    Restore {
        revision: u32,
        reason: Box<[u8]>,
    },
    MakeProject {
        name: Box<str>,
        policy: u32,
        maker: Option<u64>,
    },
    Rename {
        name: Box<str>,
    },
    RemoveProject {
        grace: Option<Duration>,
    },
    SetVisibility {
        public: bool,
    },
    SetRoles {
        holdings: Box<[party::Holding]>,
    },
    SetPool {
        person: u64,
        budget: u64,
    },
    ChangePolicy {
        change: party::PolicyChange,
    },
    Adopt {
        adoption: Adoption,
    },
    MakeService {
        name: Box<[u8]>,
        role: super::Role,
    },
    ReissueService {
        party: u64,
    },
    AccountSignIn {
        holder: party::AccountHolder,
        provider: u32,
    },
    AccountSignOut {
        holder: party::AccountHolder,
        source: u32,
    },
    AccountChange {
        holder: party::AccountHolder,
        change: party::AccountChange,
    },
    AddKey {
        provider: u32,
        join: Option<u32>,
        digest: [u8; 32],
    },
    RemoveAccount {
        account: u32,
    },
    MakeStanding {
        owner: u64,
        name: Option<Box<[u8]>>,
        member: Box<party::Member>,
        charter: Option<crate::recipes::Name>,
    },
    AmendStanding {
        task: u64,
        amendment: Box<party::Amendment>,
        charter: Option<crate::recipes::Name>,
    },
    Close {
        task: u64,
        grace: Option<Duration>,
        reason: Box<[u8]>,
    },
    Application {
        connector: u16,
        digest: [u8; 32],
    },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Batch {
    People(Box<[party::Member]>),
    Tasks(Box<[Delegate]>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Amending {
    People { amendment: Box<party::Amendment>, release: Option<u64> },
    Tasks { amendment: Box<Amendment>, keep_parameters: bool },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "the task proposal travels with its inline operation")]
pub enum Proposed {
    Batch(Batch),
    Goal { goal: Box<Delegate>, priority: u32 },
    Settings { against: u32, digest: [u8; 32] },
    Amend { task: u64, revision: u64, amendment: Box<party::Amendment> },
    Task(ProposalAction),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum NotePlace {
    People(party::NoteScope),
    Notes(notes::Scope),
}
