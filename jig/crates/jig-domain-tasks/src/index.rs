//! Durable indexes for parties' reads (protocol/store/loads.md, section 4).
pub use jig_domain_contract::ops::Endings;
use skein_lib::Wall;

/// A number ordered newest first by its stored complement.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Newest(u64);
impl Newest {
    #[must_use]
    pub const fn of(value: u64) -> Self {
        Self(!value)
    }
    #[must_use]
    pub const fn value(self) -> u64 {
        !self.0
    }
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// A result sorts before a reply of the same task and time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum UpdateObject {
    Result,
    Reply {
        message: Newest,
        activity: Newest,
    },
    /// A party proposal's retained decision, with no task owner required.
    Proposal {
        proposal: Newest,
    },
}

/// One person's result, reply or decided proposal, saved with the record it names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Update {
    pub party: u64,
    pub at: Wall,
    pub task: u64,
    pub object: UpdateObject,
}
impl Update {
    #[must_use]
    pub const fn key(self) -> Key {
        Key::Update {
            party: self.party,
            at: Newest::of(self.at.as_nanos()),
            task: Newest::of(self.task),
            object: self.object,
        }
    }
}

/// Logical store `key` for task state or financial history, with no byte encoding performed
/// in this child. (domain/tasks/README.md, section 2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    Timeline {
        task: u64,
        at: Newest,
        source: u64,
        number: u64,
    },
    /// Logical mutable live-task row.
    Live(u64),
    /// Working-set pointer retained while a live task names the ending.
    Stub(u64),
    /// Logical finite period/pool row.
    Ledger(crate::Funder),
    /// One occupied writer slot for a held resource.
    Writer(u64),
    /// Last known capacity for a connector pool.
    Pool(u64),
    /// A person-origin proposal.
    PersonProposal(u64),
    /// Logical retained ended-task row.
    Ended(u64),
    /// A past funding period.
    ClosedLedger(crate::Funder),
    /// A decided person proposal.
    DecidedProposal(u64),
    /// Immutable plan change outside the live arena.
    History {
        task: u64,
        revision: u64,
    },
    /// One immutable line in the ordered task activity range.
    Activity {
        task: u64,
        position: u64,
    },
    /// One party's update in newest-first order.
    Update {
        party: u64,
        at: Newest,
        task: Newest,
        object: UpdateObject,
    },
    Result {
        party: u64,
        position: u64,
    },
    EndedDelegate {
        requester: u64,
        task: u64,
    },
    Delegate {
        requester: u64,
        task: u64,
    },
    /// Ended tasks by requester and label, newest ended first.
    EndedByParty {
        party: u64,
        label: u32,
        ended_at: Newest,
        task: u64,
    },
    /// Listed ended tasks by project and label, newest ended first.
    EndedByProject {
        project: u32,
        label: u32,
        ended_at: Newest,
        task: u64,
    },
    /// One durable placed hold, after the existing key families.
    PlacedHold(u64),
    Attempt {
        task: u64,
        attempt: u64,
    },
    Hold {
        task: u64,
        position: u64,
    },
    /// The live task's spec, contract, authority and instructions.
    LiveCold(u64),
    Work(u64),
    Summary(u64),
    Retention {
        stage: crate::RetentionStage,
        since: Wall,
        number: u64,
    },
    /// Ended work roots by project, newest ended first.
    EndedWorkByProject {
        project: u32,
        ended_at: Newest,
        task: u64,
    },
    /// Ended tracked tasks by project, newest ended first.
    EndedTrackedByProject {
        project: u32,
        ended_at: Newest,
        task: u64,
    },
}

impl Key {
    /// Whether a restart loads this family (protocol/store/loads.md, 2).
    #[must_use]
    pub const fn live(&self) -> bool {
        match self {
            Self::Work(_)
            | Self::PlacedHold(_)
            | Self::Live(_)
            | Self::Stub(_)
            | Self::Ledger(_)
            | Self::Writer(_)
            | Self::Pool(_)
            | Self::PersonProposal(_) => true,
            Self::Summary(_)
            | Self::Retention { .. }
            | Self::LiveCold(_)
            | Self::Ended(_)
            | Self::ClosedLedger(_)
            | Self::DecidedProposal(_)
            | Self::Timeline { .. }
            | Self::History { .. }
            | Self::Attempt { .. }
            | Self::Hold { .. }
            | Self::Activity { .. }
            | Self::Update { .. }
            | Self::Result { .. }
            | Self::EndedByParty { .. }
            | Self::EndedByProject { .. }
            | Self::EndedWorkByProject { .. }
            | Self::EndedTrackedByProject { .. }
            | Self::EndedDelegate { .. }
            | Self::Delegate { .. } => false,
        }
    }
}

/// A person's result ordered by its root-issued commit position.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ResultRow {
    pub party: u64,
    pub position: u64,
    pub task: u64,
}

/// A requester-to-delegate edge retained until adoption (protocol/store/loads.md 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Edge {
    pub requester: u64,
    pub task: u64,
}

/// An ended task indexed by its requesting party (protocol/store/loads.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndedByParty {
    pub party: u64,
    pub label: u32,
    pub ended_at: Wall,
    pub task: u64,
}
impl EndedByParty {
    /// Its key, newest ended first within the party and label.
    #[must_use]
    pub const fn key(self) -> Key {
        Key::EndedByParty {
            party: self.party,
            label: self.label,
            ended_at: Newest::of(self.ended_at.as_nanos()),
            task: self.task,
        }
    }
}

/// An ended task indexed by its project when listed (protocol/store/loads.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndedByProject {
    pub project: u32,
    pub label: u32,
    pub ended_at: Wall,
    pub task: u64,
}
impl EndedByProject {
    /// Its key, newest ended first within the project and label.
    #[must_use]
    pub const fn key(self) -> Key {
        Key::EndedByProject {
            project: self.project,
            label: self.label,
            ended_at: Newest::of(self.ended_at.as_nanos()),
            task: self.task,
        }
    }
}

/// An ended work root indexed by its project (protocol/store/loads.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndedWorkByProject {
    pub project: u32,
    pub ended_at: Wall,
    pub task: u64,
}
impl EndedWorkByProject {
    /// Its key, newest ended first within the project, then task number ascending.
    #[must_use]
    pub const fn key(self) -> Key {
        Key::EndedWorkByProject {
            project: self.project,
            ended_at: Newest::of(self.ended_at.as_nanos()),
            task: self.task,
        }
    }
}

/// An ended tracked task indexed by its project (protocol/store/loads.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EndedTrackedByProject {
    pub project: u32,
    pub ended_at: Wall,
    pub task: u64,
}
impl EndedTrackedByProject {
    /// Its key, newest ended first within the project, then task number ascending.
    #[must_use]
    pub const fn key(self) -> Key {
        Key::EndedTrackedByProject {
            project: self.project,
            ended_at: Newest::of(self.ended_at.as_nanos()),
            task: self.task,
        }
    }
}

pub(crate) fn add_endings(endings: &mut Endings, other: Endings) {
    endings.done = endings.done.saturating_add(other.done);
    endings.failed = endings.failed.saturating_add(other.failed);
    endings.cancelled = endings.cancelled.saturating_add(other.cancelled);
}

pub(crate) fn with_ending(mut endings: Endings, status: crate::Status) -> Endings {
    let count = match status {
        crate::Status::Done => &mut endings.done,
        crate::Status::Failed => &mut endings.failed,
        crate::Status::Cancelled => &mut endings.cancelled,
    };
    *count = count.saturating_add(1);
    endings
}
