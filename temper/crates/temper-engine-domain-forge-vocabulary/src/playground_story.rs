//! A composition's typed playground story (temper/docs/design/playground.md, 5.1).
use alloc::boxed::Box;
use skein_lib::Duration;

/// A screenplay-local binding, not a task ID.
pub type Name = Box<[u8]>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Story {
    pub project: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub prelude: Box<[Act]>,
    pub arrival: Arrival,
    pub tours: Box<[Tour]>,
}

impl Story {
    /// The empty Widget fixture, with no acts, arrival marks or tours.
    pub fn widget() -> Self {
        Self {
            project: b"Demo".as_slice().into(),
            owner: b"playground".as_slice().into(),
            name: b"widget".as_slice().into(),
            landing: b"main".as_slice().into(),
            prelude: Box::new([]),
            arrival: Arrival::default(),
            tours: Box::new([]),
        }
    }

    /// Owner, repository and landing branch for the fake forge's setup entry.
    pub fn repository(&self) -> (&[u8], &[u8], &[u8]) {
        (&self.owner, &self.name, &self.landing)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Chat {
        name: Name,
        words: Box<[u8]>,
        ask_temper: bool,
    },
    /// Goals in the order of the offer document, empty except for a milestone.
    Accept {
        name: Name,
        chat: Name,
        way: Box<[u8]>,
        goals: Box<[Name]>,
    },
    /// Words begin with the work's title.
    Work {
        name: Name,
        way: Box<[u8]>,
        words: Box<[u8]>,
        after: Box<[Name]>,
    },
    /// Includes setting the ordinary project triager.
    Triager {
        name: Name,
        words: Box<[u8]>,
    },
    /// Waits for the named pieces to land on the project's home; sends no request.
    Await {
        landed: Box<[Name]>,
    },
}

/// Facts at arrival (temper/docs/design/protocol/setup/playground-laying.md, 2).
/// Allocation visits the chats, then the pieces, then the standing Triager.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Seed {
    pub chats: Box<[SeedChat]>,
    pub pieces: Box<[SeedPiece]>,
    pub triager: Option<SeedTriager>,
    pub brief: Option<SeedBrief>,
}

/// The bodies of committed worker turns, in conversation order.
pub type Conversation = Box<[Box<[u8]>]>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedChat {
    pub name: Name,
    pub kind: ChatKind,
    pub words: Box<[u8]>,
    pub offer: Option<SeedOffer>,
    pub conversation: Conversation,
    pub times: SeedTimes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatKind {
    AskTemper,
    Copy,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedOffer {
    pub way: Box<[u8]>,
    pub title: Box<[u8]>,
    pub words: Box<[u8]>,
    pub accepted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedPiece {
    pub name: Name,
    pub way: Box<[u8]>,
    pub title: Box<[u8]>,
    pub words: Box<[u8]>,
    pub requester: Requester,
    pub after: Box<[Name]>,
    pub spend: Option<u64>,
    pub conversation: Conversation,
    pub times: SeedTimes,
    pub state: PieceState,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Requester {
    Person,
    Chat(Name),
    Piece(Name),
    Triager,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PieceState {
    Asking { question: Box<[u8]>, choices: Box<[Box<[u8]>]>, card_question: Box<[u8]>, why: Box<[u8]> },
    Waiting,
    Running,
    Checking { files: Box<[SeedFile]>, checks: Box<[SeedCheck]> },
    Landed { files: Box<[SeedFile]>, report: Option<Box<[u8]>> },
    Ended { result: SeedResult },
}

/// One per CI context, in repository order: passed first, then at most one
/// running. Blocked contexts follow only a running context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeedCheck {
    Passed { ago: Duration },
    Running { left: Duration },
    Blocked,
}

/// How an agent inside a change ended.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SeedResult {
    Change,
    Approved { words: Box<[u8]> },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedTriager {
    pub name: Name,
    pub words: Box<[u8]>,
    /// The headline line, a newline, and the rest of the standing agent's Now.
    pub now: Box<[u8]>,
    pub conversation: Conversation,
    pub times: SeedTimes,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedBrief {
    pub points: Box<[u8]>,
    /// How long before the start the brief was written.
    pub at: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeedFile {
    pub path: Box<[u8]>,
    pub content: Box<[u8]>,
}

/// Offsets before the start, not wall readings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SeedTimes {
    pub created: Duration,
    pub activity: Duration,
}

/// Marks bind to typed receipts of the same attempt. An empty set does not wait.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Arrival {
    pub landed: Box<[Name]>,
    pub question: Option<Name>,
    pub triager: Option<Name>,
    pub checking: Option<Triaged>,
    pub landing: Option<Name>,
    pub brief: bool,
}

/// A change with this exact title and with the named role as requester.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Triaged {
    pub role: Name,
    pub title: Box<[u8]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tour {
    pub name: Name,
    pub title: Box<[u8]>,
    pub length: Box<[u8]>,
    pub request: Box<[u8]>,
    pub steps: Box<[TourStep]>,
    pub way: Name,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourStep {
    pub title: Box<[u8]>,
    pub words: Box<[u8]>,
    pub points_at: Option<TourPoint>,
    pub when: TourWhen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourPoint {
    Offer,
    ChatWork,
    Work,
    Need,
    FailedCheck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourWhen {
    Request,
    Offer,
    Accepted,
    ConcurrentGoals,
    CiFailed,
    CiPassedAgain,
    Question,
    Landed,
    MilestoneEnded,
}

/// The keyed answer (temper/docs/design/client/forge/family.md, 7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourStart {
    Started,
    Refused,
}

/// The reached step is projection state, not part of the screenplay.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TourProgress {
    pub started: bool,
    pub reached: Option<TourReached>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourReached {
    pub step: u8,
    pub revision: u32,
    pub focus: Option<TourFocus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TourFocus {
    Offer { chat: u64, offer: u32 },
    ChatWork { task: u64 },
    Work { tasks: Box<[u64]> },
    Need { task: u64, message: u64 },
    FailedCheck { task: u64 },
}
