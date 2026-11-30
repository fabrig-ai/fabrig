//! Party request payloads (jig/docs/design/domain/people/acts.md, 1–2).

use super::{Pattern, Role};
use alloc::boxed::Box;

/// Whose LLM account a party's account request is for (jig/docs/design/domain/accounts.md, 3.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccountHolder {
    /// The asking person's own; a service holds no account.
    Own,
    /// The deployment's, decided by its first owners (jig/docs/design/domain/people/README.md, section 3).
    Deployment,
}

/// One person's authoritative project role; a roles record permits at most one holding per person.
/// (jig/docs/design/domain/people/README.md, section 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Holding {
    /// Deployment person number, checked for restored references when restoration finishes.
    pub person: u64,
    pub role: Role,
}

/// Note scope named by a party; the parent translates it to the notes child.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum NoteScope {
    /// Shared deployment guidance.
    Deployment,
    /// Guidance for one project.
    Project,
    /// Guidance for one goal in the request's project.
    Goal { goal: u64 },
    /// Guidance for one connector resource pattern in the request's project.
    Resources { connector: u16, pattern: Pattern },
    /// A person's own preferences, in no project (jig/docs/design/domain/engine/briefs.md, 2.1).
    Party { party: u64 },
}

/// A person's correction or deletion of a recalled note revision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum NoteChange {
    /// Replace an entry's bounded description, body and task references.
    Correct { description: Box<[u8]>, body: Box<[u8]>, references: Box<[u64]>, recalled: u32 },
    /// Delete the entry at the revision the person saw.
    Delete { recalled: u32 },
}

/// A person's answer to a report, choice or failure contract; root translates it for tasks.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PersonResult {
    /// Approve the exact opaque state shown by this person task contract.
    Approved { state: Box<[u8]>, words: Option<Box<[u8]>> },
    /// Freeform words for a report contract.
    Report { words: Box<[u8]> },
    /// One named choice with optional explanation.
    Verdict { code: u32, words: Box<[u8]> },
    /// The person could not complete the task.
    Failure { reason: Box<[u8]> },
}

/// Keyed person's choice for a pending proposal.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProposalDecision {
    Accept,
    Reject { reason: Box<[u8]> },
    Pass,
}

/// Authenticated person's held-chat choice. Rejection words are bounded by
/// people words; root also checks child/journal bounds (jig/docs/design/domain/people/acts.md, section 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum EscalationDecision {
    /// Lift the held chat's cause and rejudge it under current conditions.
    Release,
    /// Decide once while preserving the hold.
    Reject {
        /// Bounded reason saved with the ask and held task.
        reason: Box<[u8]>,
    },
    /// Move from requester to final policy role; no further pass from that role.
    Pass,
}

/// A payer an LLM account may serve (jig/docs/design/domain/accounts-uses.md, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Use {
    Party(u64),
    Project(u32),
}

/// Holder changes to LLM accounts (jig/docs/design/domain/accounts.md, section 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AccountChange {
    LoginProgram {
        provider: u32,
        name: Box<[u8]>,
    },
    CancelLogin {
        number: u32,
    },
    LoginEnded {
        number: u32,
        exit: LoginExit,
    },
    ReadLists {
        provider: u32,
    },
    DeclareProgram {
        provider: u32,
        join: Option<u32>,
        name: Box<[u8]>,
    },
    CheckProgram {
        source: u32,
    },
    AddKey {
        provider: u32,
        join: Option<u32>,
        digest: [u8; 32],
    },
    ReplaceKey {
        source: u32,
        digest: [u8; 32],
    },
    RemoveKey {
        source: u32,
    },
    Resume {
        source: u32,
    },
    Remove {
        account: u32,
    },
    MoveAccount {
        account: u32,
        place: u32,
    },
    MoveSource {
        account: u32,
        source: u32,
        place: u32,
    },
    SetUses {
        account: u32,
        uses: Option<Box<[Use]>>,
    },
    MoveOut {
        account: u32,
    },
    Written {
        number: u32,
    },
    MoveIn {
        digest: [u8; 32],
    },
    /// Finish the party's sign-in under `source`, carrying its browser's address as a key is (jig/docs/design/domain/accounts.md, section 5).
    FinishSignIn {
        source: u32,
        digest: [u8; 32],
    },
}

/// A program's terminal status (jig/docs/design/domain/terminal-login.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LoginExit {
    Exited { code: u8 },
    Killed { signal: u8 },
    NotStarted,
}

/// Whether an accepted settings revision moves running work (jig/docs/design/domain/engine/settings.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Running {
    Stays,
    Moves,
}
