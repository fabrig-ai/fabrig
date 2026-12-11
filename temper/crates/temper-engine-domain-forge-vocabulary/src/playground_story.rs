//! A composition's typed playground story (temper/docs/design/playground.md, 5.1).
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

/// A screenplay-local binding, not a task ID.
pub type Name = Box<[u8]>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Story {
    pub project: Box<[u8]>,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub tours: Box<[Tour]>,
}

impl Story {
    /// The Widget fixture, with no tours.
    pub fn widget() -> Self {
        Self {
            project: b"Demo".as_slice().into(),
            owner: b"playground".as_slice().into(),
            name: b"widget".as_slice().into(),
            landing: b"main".as_slice().into(),
            tours: Box::new([]),
        }
    }

    /// Owner, repository and landing branch for the fake forge's setup entry.
    pub fn repository(&self) -> (&[u8], &[u8], &[u8]) {
        (&self.owner, &self.name, &self.landing)
    }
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
    pub panel: Option<TourPanel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourPanel {
    pub title: Option<Box<[u8]>>,
    pub words: Box<[u8]>,
    pub waiting: Option<Box<[u8]>>,
    pub quote: Option<Box<[u8]>>,
    pub look: Box<[TourLook]>,
    pub waiting_look: Box<[TourLook]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourLook {
    pub at: TourPlace,
    pub words: Box<[u8]>,
    pub label: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourPlace {
    Chat,
    Work,
    Home,
    Terminal,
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
    QuestionAnswered,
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
    pub chat: Option<u64>,
    pub work: Option<u64>,
    pub answered_question: Option<TourQuestion>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TourQuestion {
    pub task: u64,
    pub message: u64,
    pub card: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourReached {
    pub step: u8,
    pub revision: u32,
    pub focus: Option<TourFocus>,
    pub since: Option<Wall>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TourFocus {
    Offer { chat: u64, offer: u32 },
    ChatWork { task: u64 },
    Work { tasks: Box<[u64]> },
    Need { task: u64, message: u64 },
    FailedCheck { task: u64 },
}
