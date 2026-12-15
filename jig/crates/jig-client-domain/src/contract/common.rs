//! Owned facts, identities and bounded text shared within the client vocabulary.
//! No engine or application type crosses here. Text is checked before ownership
//! moves in; list owners choose capacities from limits. See client/domain/contract/documents.md.
use super::PhaseClass;
use alloc::boxed::Box;
use skein_lib::{List, Wall};
/// Owned UTF-8 text, checked by its owner before it is kept.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Text {
    bytes: Box<[u8]>,
}
impl Text {
    /// Text with no bytes.
    #[must_use]
    pub fn empty() -> Self {
        Self { bytes: Box::default() }
    }

    /// Takes UTF-8 bytes only when their length fits the owner's bound.
    pub fn new(bytes: Box<[u8]>, limit: u32) -> Result<Self, Box<[u8]>> {
        if bytes.len() > skein_lib::length::usize_of(limit) || !skein_lib::bytes::is_utf8(&bytes) {
            return Err(bytes);
        }
        Ok(Self { bytes })
    }
    /// UTF-8 words for showing.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// Whether the already decoded text fits another owner's byte bound.
    #[must_use]
    pub fn fits(&self, limit: u32) -> bool {
        self.bytes.len() <= skein_lib::length::usize_of(limit)
    }
    /// Moves the bytes to their next owner.
    #[must_use]
    pub fn into_bytes(self) -> Box<[u8]> {
        self.bytes
    }
}
/// Owned opaque bytes, checked against their owner's bound before being kept.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bytes {
    bytes: Box<[u8]>,
}
impl Bytes {
    /// Takes opaque bytes only when their length fits the owner's bound.
    pub fn new(bytes: Box<[u8]>, limit: u32) -> Result<Self, Box<[u8]>> {
        if bytes.len() > skein_lib::length::usize_of(limit) {
            return Err(bytes);
        }
        Ok(Self { bytes })
    }
    /// The complete opaque bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// Whether the bytes fit another owner's byte bound.
    #[must_use]
    pub fn fits(&self, limit: u32) -> bool {
        self.bytes.len() <= skein_lib::length::usize_of(limit)
    }
    /// Moves the complete bytes to their next owner.
    #[must_use]
    pub fn into_bytes(self) -> Box<[u8]> {
        self.bytes
    }
}

/// The version of one independently decidable thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Revision {
    pub value: u64,
}

/// The actual maker of a proposal (client/domain/contract/requests.md, 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proposer {
    /// A task's proposal store.
    Task(u64),
    /// A party's proposal store.
    Party(u64),
}

/// A proposal named by its typed maker and local number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProposalKey {
    pub proposer: Proposer,
    pub number: u64,
}

/// One object in the working set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKey {
    /// A task.
    Task(u64),
    /// A proposal.
    Proposal(ProposalKey),
    /// A held task.
    Escalation(u64),
    /// A question in a task inbox.
    Question { task: u64, message: u64 },
    /// Words in a task inbox.
    Words { task: u64, message: u64 },
    /// A task carried out by a party.
    PersonTask(u64),
    /// A task result.
    Result(u64),
    /// A note in its project's page.
    Note { project: u32, note: u64 },
}

/// Whether a party has a person at its client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartyKind {
    /// A person.
    Person,
    /// A service with no view.
    Service,
}

/// Who acted, as display facts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Party {
    pub number: u64,
    pub kind: PartyKind,
    pub name: Text,
}

/// Who made a recorded change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Actor {
    /// A party.
    Party(u64),
    /// A task.
    Task(u64),
    /// The deployment.
    Deployment,
    /// A deployment decision scoped to this project.
    ProjectDeployment { project: u32 },
}

/// The kind of executor carrying out a task.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
/// Job tasks: jig/docs/design/client/domain/contract/documents.md, 7.
pub enum ChipExecutor {
    /// An agent and its charter.
    Agent {
        charter: u32,
        /// The project's charter name when bound by name.
        scope: Option<Box<[u8]>>,
        /// The kind name while the agent's task is live.
        kind: Option<Box<[u8]>>,
    },
    /// A connector procedure.
    Procedure {
        connector: u16,
        kind: u32,
    },
    /// A named party.
    Party {
        party: u64,
    },
    /// Any party holding a role.
    Role {
        project: u32,
        role: u32,
    },
    Job {
        kind: u32,
    },
}

/// The task phase, without words from the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Waiting on dependencies or holds.
    Waiting,
    /// Active and waiting for news.
    Idle,
    /// Due to run.
    Due,
    /// Preparing a host.
    Preparing,
    /// Claimed by a host.
    Claimed,
    /// A run is live.
    Running,
    /// Waiting to retry.
    BackingOff,
    /// An executor is active.
    Active,
    /// Closing its children and effects.
    Closing,
    /// Held for a decision.
    Held,
    /// Ended, with no specific outcome supplied by the phase value.
    Ended,
    /// Ended successfully.
    Done,
    /// Ended with failure.
    Failed,
    /// Cancelled.
    Cancelled,
}

impl Phase {
    /// The class a task query selects by.
    #[must_use]
    pub const fn class(self) -> PhaseClass {
        match self {
            Self::Waiting => PhaseClass::Waiting,
            Self::Held => PhaseClass::Held,
            Self::Closing => PhaseClass::Closing,
            Self::Ended | Self::Done | Self::Failed | Self::Cancelled => PhaseClass::Ended,
            Self::Idle
            | Self::Due
            | Self::Preparing
            | Self::Claimed
            | Self::Running
            | Self::BackingOff
            | Self::Active => PhaseClass::Working,
        }
    }
}

/// An application value named without carrying its type.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ApplicationPart {
    /// The connector name, supplied by its own view words.
    Connector { connector: u16 },
    /// A resource in its connector.
    Resource { connector: u16, path: List<Box<[u8]>> },
    /// An effect or read kind.
    Kind { connector: u16, kind: u16 },
    /// A task panel.
    Panel { connector: u16, task: u64 },
    /// A connector result.
    Result { connector: u16, task: u64 },
    /// A proposed effect.
    Effect { connector: u16, proposal: ProposalKey },
    /// A connector's proposed effect, keyed by its supplied raw number.
    OwnerEffect { connector: u16, proposal: u64 },
    /// An actual outbox entry in its supplied owner scope, independent of an effect proposal.
    Outbox { connector: u16, scope: PartScope, entry: u64 },
    /// The connector facts about a hold.
    Hold { connector: u16, task: u64 },
    /// A connector project summary.
    Project { connector: u16, project: u32 },
    /// A connector deployment summary.
    Deployment { connector: u16 },
}

/// The scope of a note.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NoteScope {
    /// Deployment wide.
    Deployment,
    /// In a project.
    Project(u32),
    /// On a resource pattern.
    Resource { project: u32, connector: u16, pattern: super::Pattern },
    /// For one goal.
    Task { project: u32, task: u64 },
    /// Read-only list of a project's goal-scoped notes, without bodies.
    Tasks { project: u32 },
    /// A person's own preferences, in no project (domain/engine/briefs.md, 2.1).
    Party { party: u64 },
}

/// How an object ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ending {
    /// The complete ending supplied by a task owner, separate from other terminal objects.
    Task(Box<super::ChipEnding>),
    /// Completed.
    Done,
    /// Failed with a reason.
    Failed { reason: Option<Text> },
    /// Cancelled by its actor.
    Cancelled { by: Actor, reason: Option<Text>, at: Option<Wall> },
    /// Withdrawn by its proposer.
    Withdrawn { reason: Text },
    /// Decided by a party.
    Decided { by: u64, party: Option<Party>, how: Option<Decision>, at: Wall },
    /// A corrected or deleted object is no longer present.
    Deleted,
}

/// The decision made about a proposal or escalation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Decision {
    /// Accepted.
    Accepted,
    /// Rejected with a reason.
    Rejected { reason: Text },
    /// Passed to a holder above.
    PassedUp,
    /// Released, with a choice for an uncertain effect.
    Released { again: Option<bool> },
    /// Left held with a reason.
    LeftHeld { reason: Text },
}

/// A turn named independently of its text offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TurnName {
    pub attempt: u64,
    pub number: u32,
}

/// A count whose upper bound may have been reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Count {
    pub value: u32,
    pub limited: bool,
}

/// The owner-supplied scope of a part's application document (client/domain/contract/watches.md, 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartScope {
    Project(u32),
    Deployment,
}
