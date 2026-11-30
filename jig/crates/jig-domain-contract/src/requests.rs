//! Values carried by an application request (jig/docs/design/domain/connectors.md, 2).

use crate::ops::{
    CallKey, Op, Outcome, Role,
    party::{Again, Holding},
};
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
        retention: Duration,
    },
    /// Operation that ends later: take up the admitted call under `owner`.
    /// Answer through the hosts' port or through the work it makes.
    Call { owner: Token, to: ReplyTo, key: CallKey, deadline: Wall },
    /// Operation that ends later: take up the admitted ask under `owner`.
    /// Answer through `Hosting::Asked`.
    Asked { owner: Token, channel: Token, run: Token, attempt: Token, number: u64 },
    /// Notification: drop the prepared request; no answer.
    Drop { owner: Token },
    /// Notification: the request's core part completed; no answer to the notification.
    PartAnswered { request: Token, outcome: Outcome },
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
    /// Run a core part under the admitted request; answered by `Ask::PartAnswered`.
    Part { request: Token, intent: PartyIntent },
    /// The retained outcome of the request, or why it may need trying again.
    Decided { request: Token, outcome: Result<Token, Again> },
    /// Unasked: the subjects that changed.
    Marked { subjects: List<Token> },
}
