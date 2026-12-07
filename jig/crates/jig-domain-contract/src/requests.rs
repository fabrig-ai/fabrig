//! Values carried by an application request (jig/docs/design/domain/connectors.md, 2).

use crate::effects::OutboxOutcome;
use crate::ops::{
    CallKey, Op, Outcome, Role, RunContext, Tools,
    party::{Again, Holding},
};
use crate::procedures::DelegationContext;
use alloc::boxed::Box;
use skein_lib::{Duration, List, ReplyTo, Token, Wall};

/// Role scope named by an application's client (`client/domain/contract/watches.md`, 1.1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ApplicationScope {
    /// A party must hold a role in this project.
    Project(u32),
    /// A party must hold a deployment role.
    Deployment,
    /// The signed-in party's values across projects, without a role check.
    Own,
}

impl ApplicationScope {
    /// The people child's project identity for this scope.
    #[must_use]
    pub fn project(self) -> u32 {
        match self {
            Self::Project(project) => project,
            Self::Deployment => 0,
            Self::Own => unreachable!("own scope has no project"),
        }
    }
}

/// The part of a party's act compared under its key and kept with its answer (domain/operations.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PartyIntent {
    pub scope: ApplicationScope,
    pub ops: List<Op>,
    pub compound: bool,
}

impl PartyIntent {
    /// One operation, not an explicitly grouped request.
    #[must_use]
    pub fn one(scope: ApplicationScope, op: Op) -> Self {
        let mut ops = List::with_capacity(1);
        ops.push(op).expect("one operation");
        Self { scope, ops, compound: false }
    }

    /// An operation that was requested alone, not part of a compound.
    #[must_use]
    pub fn single(&self) -> Option<&Op> {
        if let [op] = self.ops.as_slice()
            && !self.compound
        {
            Some(op)
        } else {
            None
        }
    }

    /// The project named by this request, excluding deployment and own scope.
    #[must_use]
    pub fn named_project(&self) -> Option<u32> {
        match self.scope {
            ApplicationScope::Project(project) => Some(project),
            ApplicationScope::Deployment | ApplicationScope::Own => None,
        }
    }

    /// The project number used to consult roles and route a decision.
    #[must_use]
    pub fn project(&self) -> u32 {
        self.named_project().unwrap_or(0)
    }

    /// A roster replacement borrows the members checked and linked by people.
    #[must_use]
    pub fn roster(&self) -> Option<(u32, &[Holding])> {
        if let Some(Op::SetRoles { holdings }) = self.single() { Some((self.named_project()?, holdings)) } else { None }
    }
}

/// A run's facts at the decision that takes up its request.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Caller {
    pub context: Box<RunContext>,
    /// Delegation within today's rules and project executor ceilings, for composing new delegates.
    /// The caller's stored authority is in `context`.
    pub delegation: DelegationContext,
    /// Whether the calling task's project still takes requests in this decision.
    pub project_open: bool,
    /// Tool families in the executor's current charter, or none without one.
    pub tools: Tools,
    /// Deployment settings' masks for each tool family, independent of the charter's tools.
    pub tool_families: crate::settings::ToolFamilies,
    /// The requesting person's creating offer in this project, or its refusal.
    /// Absent for a task or deployment requester.
    pub creating_offer: Option<Box<Result<crate::settings::rules::Authority, crate::ops::party::Refusal>>>,
    /// The calling task's project roster in this decision.
    pub roster: crate::settings::Roster,
    /// Priority for a new tracked goal at the tail of this project.
    pub tail_priority: u32,
}

/// A task named in a connector exchange. These facts are for the connector, not a party's answer.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NamedTask {
    pub task: u64,
    /// `None` when the task is not live or outside the scope of the exchange.
    pub context: Option<Box<RunContext>>,
    /// The live task's delegation within the current executor ceilings, if its context is supplied.
    pub handed_down: Option<DelegationContext>,
    /// A live conversation in an open project, requested by this party.
    pub live_conversation_requester: Option<u64>,
}

/// A question the calling task names as one it answers.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Answering {
    pub question: u64,
    /// The asking task's context if the question is open for this conversation and its requester.
    pub asker: Option<Box<RunContext>>,
    /// The question as its asker wrote it, present with the asking task.
    pub words: Option<Box<[u8]>>,
}

/// What remains for a connector to do with a call. A settled answer goes
/// straight back to its host, so it never reaches the connector here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Disposition {
    Fresh,
    /// A core decision exists, but no rendered answer has been kept yet.
    Decided,
    /// The kept effect's part; resume or render it without making a new effect.
    Effect {
        connector: u16,
        entry: u64,
        deadline: Wall,
        outcome: Option<OutboxOutcome>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartyKind {
    Person,
    Service,
}

/// One party's membership in an ordinary project.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProjectRole {
    pub project: u32,
    pub role: Role,
}

/// Authenticated facts not included in the scope's admitted role.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct PartyFacts {
    pub login: Box<[u8]>,
    pub kind: PartyKind,
    pub deployment_role: Option<Role>,
    pub project_roles: Box<[ProjectRole]>,
    /// The creating offer, or its refusal, for a request naming a project.
    pub creating_offer: Option<Box<Result<crate::settings::rules::Authority, crate::ops::party::Refusal>>>,
    /// The named project's roster, if the request names a project.
    pub roster: Option<crate::settings::Roster>,
}

/// What the engine asks of an application request connector.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Operation that ends later: decide the admitted request and answer with `Up::Decided`.
    /// The connector can ask for the request's core part first with `Up::Part`.
    Decide {
        request: Token,
        token: Token,
        owner: Token,
        person: u64,
        scope: ApplicationScope,
        role: Option<Role>,
        facts: PartyFacts,
        named_tasks: Box<[NamedTask]>,
        retention: Duration,
    },
    /// Operation that ends later: take up the admitted call under `owner`.
    /// Answer through the hosts' port or through the work it makes.
    Call {
        owner: Token,
        to: ReplyTo,
        key: CallKey,
        deadline: Wall,
        caller: Box<Caller>,
        disposition: Disposition,
        named_tasks: Box<[NamedTask]>,
        answering: Option<Answering>,
    },
    /// Operation that ends later: take up the admitted ask under `owner`.
    /// Answer through `Hosting::Asked`.
    Asked {
        owner: Token,
        channel: Token,
        run: Token,
        attempt: Token,
        number: u64,
        caller: Box<Caller>,
        named_tasks: Box<[NamedTask]>,
        /// Workspace inputs requested at take-up; no new preparation is started.
        workspace: Option<Box<crate::parts::Preparation>>,
    },
    /// Notification: drop the prepared request; no answer.
    Drop { owner: Token },
    /// Facts for the admitted application's next decision, if its sign-in still stands.
    Continued { request: Token, facts: Option<PartyFacts>, named_tasks: Box<[NamedTask]> },
    /// Notification: the request's core part completed; no answer to the notification.
    /// `closed` marks a Cancel that named a closing, ended or unknown task.
    PartAnswered { request: Token, outcome: Outcome, closed: bool },
    /// Notification: the engine kept the named call's core part.
    Kept { key: CallKey },
    /// Notification: the result of `Up::Reserve` in the same step.
    Reserved { request: Token, reserved: bool },
}

/// An application request connector's parts, decisions and change marks.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Up {
    /// Reserve a named call while reading its input; answered by `Ask::Reserved`.
    Reserve { request: Token, key: CallKey },
    /// Keep a party’s unfinished application key fenced until the connector frees it.
    KeyHeld { party: u64, key: [u8; 16], digest: [u8; 32] },
    /// Forget the requesting connector’s unfinished application key.
    KeyFreed { party: u64, key: [u8; 16] },
    /// Continue the admitted application, with fresh facts for its next decision.
    Continue { request: Token, named: Box<[u64]> },
    /// Run a core part under the admitted request; answered by `Ask::PartAnswered`.
    Part { request: Token, intent: PartyIntent },
    /// The retained outcome of the request, or why it may need trying again.
    Decided { request: Token, outcome: Result<Token, Again> },
    /// Unasked: the subjects that changed.
    Marked { subjects: List<Token> },
}
