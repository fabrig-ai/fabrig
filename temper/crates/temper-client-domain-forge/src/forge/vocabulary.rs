//! The forge family in domain words, independent of its wire (client/forge/records.md).
use alloc::boxed::Box;
use jig_client::contract::{EntranceRefusal, Refusal};
/// The forge's one address: the adoption page for a project (client/forge/family.md,
/// 5); reached from the navigation's link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Address {
    Adopt { project: u32 },
}

/// A repository's role, as the forge connector's `Role`, in its order;
/// the form offers `Owned`, `Fork` and `Context`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Owned,
    Adopted,
    Fork,
    Context,
}

/// A person's keyed adoption (03.2's `Adopt`, field for field): sent by
/// the form through the request table; ended by one `Answer`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Adoption {
    pub project: u32,
    pub home: bool,
    pub forge: u16,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub prefix: Box<[u8]>,
    pub role: Role,
    pub landing: Box<[u8]>,
    pub ci: bool,
    pub checks: Box<[u32]>,
}

/// What temper may do in an adopted repository (03.2's `Kinds`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "each flag is one kind of the forge's, as the wire's record has it")]
pub struct Kinds {
    pub read: bool,
    pub push: bool,
    pub open: bool,
    pub land: bool,
    pub review: bool,
    pub status: bool,
    pub comment: bool,
    pub issue: bool,
    pub branch: bool,
}

/// A branch protection rule as the forge connector read it (03.2's `Rule`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rule {
    pub branch: Box<[u8]>,
    pub contexts: Box<[Box<[u8]>]>,
    pub approvals: u32,
    pub dismiss_stale: bool,
}

/// Whether branch protection was read (03.2's `Protection`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Protection {
    Unknown,
    Absent,
    Rule(Rule),
}

/// The repository as the forge connector recorded it (03.2's `Adopted`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Adopted {
    pub forge: u16,
    pub repository: u32,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub landing: Box<[u8]>,
    pub role: Role,
    pub home: bool,
    pub kinds: Kinds,
    pub protection: Protection,
}

/// The forge connector's reasons (03.2's `ForgeReason`; client/forge/family.md, 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    NoSuchForge,
    NotFound,
    NoAccess,
    Refused,
    InFlight,
    TooLarge,
    Unreachable,
    InvalidAnswer,
    AnotherProject,
    HomeHeld,
    PrefixOccupied,
}

/// The adoption's terminal, as the routing decoded it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answer {
    /// The forge connector adopted it.
    Adopted(Adopted),
    /// The core refused the adoption the root made on the party's behalf.
    CoreRefused(Refusal),
    /// The forge connector refused it.
    ForgeRefused(Reason),
    /// jig refused the request at admission; it never reached the connector.
    EntranceRefused(EntranceRefusal),
    /// The outcome's retention ended: whether it was adopted is unknown
    /// (03.2's `unknown`, sent for 02.2's `Delivery::Application` with none).
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Served {
    Unknown,
    Yes,
    OutOfDate,
}

/// The group's reason rendered as text: each invalid byte may need a UTF-8 replacement.
pub const PLAYGROUND_WHY_BYTES: u32 =
    temper_client_protocol_wire::SET_UP_WHY_BYTES.checked_mul(3).expect("reason text fits");

/// The first-password file path rendered as text: each invalid byte may need a UTF-8 replacement.
pub const OWNED_PASSWORD_BYTES: u32 =
    temper_client_protocol_wire::v1::CEILINGS.owned_forge_password.checked_mul(3).expect("password path text fits");

/// The playground as the client reads it (temper/docs/design/client/forge/family.md, 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playground {
    pub state: PlaygroundState,
    pub forge: u16,
    pub project: Option<u32>,
    pub provider: u32,
    pub owner: Box<[u8]>,
    pub name: Box<[u8]>,
    pub cues: Box<[Box<[u8]>]>,
    pub tours: Box<[PlaygroundTour]>,
}

impl Playground {
    /// Only a story without tours suggests requests in the browser.
    #[must_use]
    pub fn suggestion(&self, index: usize) -> Option<&[u8]> {
        if self.tours.is_empty() { Some(self.cues.get(index)?) } else { None }
    }

    #[must_use]
    pub fn suggestion_count(&self) -> usize {
        if self.tours.is_empty() { self.cues.len() } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaygroundState {
    Starting,
    Running,
    Resetting,
}

/// Guided requests, in screenplay order (temper/docs/design/client/forge/family.md, 7.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaygroundTour {
    pub name: Box<[u8]>,
    pub title: Box<[u8]>,
    pub length: Box<[u8]>,
    pub request: Box<[u8]>,
    pub steps: Box<[TourStep]>,
    pub started: bool,
    pub reached: Option<TourReached>,
    pub chat: Option<u64>,
    pub work: Option<u64>,
    pub answered_question: Option<TourQuestion>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TourQuestion {
    pub task: u64,
    pub message: u64,
    pub card: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TourStep {
    pub title: Box<[u8]>,
    pub words: Box<[u8]>,
    pub points_at: Option<TourPoint>,
    pub when: TourWhen,
    pub panel: Option<TourPanel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TourPanel {
    pub title: Option<Box<[u8]>>,
    pub words: Box<[u8]>,
    pub waiting: Option<Box<[u8]>>,
    pub quote: Option<Box<[u8]>>,
    pub look: Box<[TourLook]>,
    pub waiting_look: Box<[TourLook]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TourLook {
    pub at: TourPlace,
    pub words: Box<[u8]>,
    pub label: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TourPlace {
    Chat,
    Work,
    Home,
    Terminal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TourPoint {
    Offer,
    ChatWork,
    Work,
    Need,
    FailedCheck,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TourReached {
    pub step: u8,
    pub revision: u32,
    pub focus: Option<TourFocus>,
    pub since: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TourFocus {
    Offer { chat: u64, offer: u32 },
    ChatWork { task: u64 },
    Work { tasks: Box<[u64]> },
    Need { task: u64, message: u64 },
    FailedCheck { task: u64 },
}

/// The wire bounds on playground repository names.
pub const PLAYGROUND_FIELD_BYTES: u32 = temper_client_protocol_wire::v1::CEILINGS.playground_answer_owner;
