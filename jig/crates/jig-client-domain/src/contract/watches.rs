//! Level-triggered subjects and one-terminal watches; client/domain/contract/watches.md, 1.
//! Deliveries replace the previous document. Run text alone is offset based and
//! provisional, and never resets text belonging to an earlier turn.
use super::{Chip, CurrentCall, LiveCall, Me, Task, Text, TurnName};
use alloc::boxed::Box;
use skein_lib::{List, Wall};
/// A live subject followed by one unkeyed watch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    Settings,
    /// The frame, always open.
    Me,
    /// A task.
    Task {
        task: u64,
    },
    /// A bounded live subtree.
    Tree {
        task: u64,
        window: u32,
    },
    /// A bounded set of task chips.
    Chips {
        tasks: List<u64>,
    },
    /// The party’s inbox across projects or for one project.
    Inbox {
        window: u32,
        project: Option<u32>,
        parts: List<super::PartAsk>,
    },
    /// Filtered live tasks in one project.
    Tasks {
        query: super::TaskQuery,
        window: u32,
    },
    /// A task run text from the client offset.
    Run {
        task: u64,
        turn: Option<ProvisionalTurnName>,
        offset: u32,
    },
    /// Deployment capacity.
    Deployment,
    /// The signed-in party's accounts.
    Accounts,
    /// A terminal offered for a program's login (domain/terminal-login.md, 5).
    Terminal {
        terminal: u64,
    },
    /// A project's whole live task census.
    Summary {
        project: u32,
    },
}

/// A whole current watch value, except the run text stream.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Delivery {
    Settings(Box<super::SettingsDocument>),
    /// Whole authentic project owner document.
    Project(Box<super::Project>),
    /// The frame.
    Me(Box<Me>),
    /// A task.
    Task(Box<Task>),
    /// Whole supplied pending owner proposal.
    Proposal(Box<super::Proposal>),
    /// Whole subtree owner facts.
    Tree(Box<super::Tree>),
    /// The named chips.
    Chips(List<Chip>),
    /// Whole exact owner Inbox, preserving both allocated groups.
    Inbox(Box<super::Inbox>),
    /// Filtered live project tasks.
    Tasks(Box<super::Tasks>),
    /// Whole current run, including a call independent of provisional writing.
    RunState(Box<RunState>),
    /// Provisional text delivered by the stream, independent of owner documents.
    Run(Box<RunText>),
    /// Whole deployment-owned facts and diagnostics.
    Deployment(Box<super::Deployment>),
    /// Whole party account facts.
    Accounts(Box<super::Accounts>),
    Terminal(Box<super::Terminal>),
    Summary(ProjectSummary),
}

/// A project's whole live task census (client/domain/contract/documents.md, 1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectSummary {
    pub names: List<SummaryName>,
    pub queued: u32,
    pub idle: u32,
    pub waiting: u32,
    pub closing: u32,
    pub paused: u32,
    pub stuck: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SummaryName {
    pub name: Box<[u8]>,
    pub count: u32,
    pub mark: u8,
}

/// Current owner run state; absent writing does not assert a call ended.
/// The committed position is owner progress, not activity already read by the client.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RunState {
    pub task: u64,
    pub attempt: Option<u64>,
    pub committed_turn: u32,
    pub writing: Option<RunText>,
    pub call: Option<CurrentCall>,
    /// Current snapshot, in start order; the host's command numbers stay on the engine.
    pub background: List<Background>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Background {
    pub description: Option<Box<[u8]>>,
    pub began: Wall,
}

/// A provisional retry's actual attempt and activation turn, independent of a committed turn name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvisionalTurnName {
    pub attempt: u64,
    pub number: u32,
    pub retry: u32,
}
impl ProvisionalTurnName {
    /// The attempt/turn projection used by activity fences; it does not attest a commit.
    #[must_use]
    pub const fn turn(self) -> TurnName {
        TurnName { attempt: self.attempt, number: self.number }
    }
}

/// Provisional text named by retry, with explicit offset and truncation.
/// A cut delivery replaces retained text from its supplied origin.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RunText {
    pub attempt: u64,
    pub began: Option<Wall>,
    pub turn: ProvisionalTurnName,
    pub from: u32,
    pub through: u32,
    pub text: Text,
    pub cut: bool,
    pub call: Option<LiveCall>,
    pub writing: Option<WritingCall>,
}

/// The provider call whose provisional input is being written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WritingCall {
    pub id: Text,
    pub tool: Text,
    pub from: u32,
    pub through: u32,
    pub input: Text,
    pub cut: bool,
}

/// A delivery refused at the receiving bound for this field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TooLarge {
    pub field: &'static str,
    pub bound: u64,
}

/// A nonterminal watch event.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WatchEvent {
    /// Admitted, awaiting a delivery.
    Opened,
    /// The first `me` in the hello, or a run's streamed text.
    Delivered(Delivery),
    /// A whole document and the digest to name when reopening its watch.
    Document { value: Delivery, digest: [u8; 32] },
    /// A refused delivery; streamed text has no digest.
    TooLarge { refused: TooLarge, digest: Option<[u8; 32]> },
    /// A reopened watch's document is the one already held.
    Unchanged,
    /// The heartbeat.
    Alive,
    /// The client is reopening this handle; its held document may be old.
    Behind,
}

/// The one terminal of an open watch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WatchEnd {
    /// Its owner version is not served.
    NotServed,
    /// Closed by the client.
    Closed,
    /// Its connection failed.
    Dropped,
    /// No visible subject.
    Unknown,
    /// The party may no longer see it.
    NotAllowed,
    /// The engine watch limit is full.
    Busy,
    /// The subject ended and left live state.
    SubjectEnded,
    /// The sign in ended.
    SignedOut,
    /// The engine is stopping.
    Stopping,
}
