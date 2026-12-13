//! A holder's durable copy, its offers and the facts of a turn (temper/docs/design/domain/copies/README.md, 2).
use crate::{FindingHolding, HoldingView};
use alloc::boxed::Box;
use skein_forge::api::Commit;
use skein_lib::{Decimal, Duration, Wall, bytes};

/// A person's standing offers (temper/docs/design/domain/copies/following.md, 7).
pub const OFFERS_SUBJECT: u64 = 1 << 57;
/// A person's live chats, across projects or in one project (domain/copies/following.md, 7).
pub const CHATS_SUBJECT: u64 = 1 << 56;
pub const CHAT_ROWS: u32 = 32;
pub const CHAT_ROOTS: u32 = 16;

pub const STANDING_OFFERS: u32 = 64;
pub const ATTEND_LEASE: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Attend {
    pub chat: u64,
    pub leave: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AttendAnswer {
    Attended,
    Unknown,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct StandingOffer {
    pub chat: u64,
    pub number: u32,
    pub way: Option<Box<[u8]>>,
    pub title: Box<[u8]>,
    pub prompt: Option<Box<[u8]>>,
    pub attended: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Offers {
    pub rows: Box<[StandingOffer]>,
    pub cut: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Chats {
    pub rows: Box<[ChatRow]>,
    pub cut: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChatRow {
    pub chat: u64,
    pub project: u32,
    pub title: Box<[u8]>,
    pub last_activity: Wall,
    pub state: CopyState,
    pub change: Option<CopyChangeView>,
    pub started: Box<[CopyStartedView]>,
    pub cut: bool,
}

impl Chats {
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        let mut size = size_of_val(self.rows.as_ref());
        for row in &self.rows {
            size = size.saturating_add(row.title.len()).saturating_add(size_of_val(row.started.as_ref()));
            if let Some(change) = &row.change {
                size = size.saturating_add(change.state.len());
            }
            for work in &row.started {
                size = size.saturating_add(work.owned_bytes());
            }
        }
        size
    }
}

const COPY_SUBJECT_BIT: u64 = 1 << 63;

/// A chat stops accepting offers and following work at the start of its close.
#[must_use]
pub const fn copy_closed(phase: &jig_domain_core_vocabulary::tasks::Phase, grace: bool) -> bool {
    use jig_domain_core_vocabulary::tasks::{Phase, Was};
    grace
        || match phase {
            Phase::Closing(_) | Phase::Held { was: Was::Closing(_), .. } | Phase::Ended(_) => true,
            Phase::Waiting | Phase::Active(_) | Phase::Held { was: Was::Waiting | Was::Active(_), .. } => false,
        }
}

/// A copy record's subject tags its holder's task number.
#[must_use]
pub const fn copy_subject(task: u64) -> u64 {
    COPY_SUBJECT_BIT | task
}

/// Decode a tagged copy subject; an untagged number names no copy subject.
#[must_use]
pub const fn copy_task(subject: u64) -> Option<u64> {
    if subject > COPY_SUBJECT_BIT { Some(subject & !COPY_SUBJECT_BIT) } else { None }
}

/// Start sending a file to a chat (temper/docs/design/domain/copies/files.md, 3.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SendFile {
    pub task: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
}

/// The next piece of a file being sent (temper/docs/design/domain/copies/files.md, 3.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FilePiece {
    pub task: u64,
    pub number: u64,
    pub offset: u32,
    pub bytes: Box<[u8]>,
}

/// The file forms after the root has checked the named task's visibility.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FileUpload {
    Start(SendFile),
    Piece(FilePiece),
}

impl FileUpload {
    #[must_use]
    pub fn task(&self) -> u64 {
        match self {
            Self::Start(call) => call.task,
            Self::Piece(call) => call.task,
        }
    }
}

/// The person and lifecycle of a visible chat, joined by the root.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FileChat {
    pub requester: u64,
    pub closed: bool,
    pub during_turn: bool,
    pub received: Box<[u8]>,
}

/// The terminal answer to a start or a piece (temper/docs/design/domain/copies/files.md, 3.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum FileAnswer {
    Sent { task: u64, number: u64, received: u32, admitted: bool },
    Refused(Box<[u8]>),
}

/// A sent file as listed in task show (temper/docs/design/domain/copies/files.md, 5.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SentFileLine {
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub at: Wall,
    pub state: SentFileState,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SentFileState {
    Incoming { received: u32 },
    Waiting,
    Sent { run: u64 },
}

/// A handed file as listed in task show (temper/docs/design/domain/copies/files.md, 5.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HandedFileLine {
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub run: u64,
    pub at: Wall,
}

/// The copy's readable facts, joined to the holder and change at the root.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyView {
    pub branch: Box<[u8]>,
    pub head: Commit,
    pub base: Commit,
    pub saved: Option<CopySaveView>,
    pub conflicts: Box<[Box<[u8]>]>,
    pub offer: Option<CopyOfferView>,
    pub offers: Box<[CopyOfferView]>,
    pub change: Option<CopyChangeView>,
    pub asks: Box<[CopyAsk]>,
    pub state: CopyState,
    pub exits: Box<[CopyExitView]>,
    pub started: Box<[CopyStartedView]>,
    pub attended: bool,
    pub repair_holding: Option<HoldingView>,
    pub sent_files: Box<[SentFileLine]>,
    pub handed_files: Box<[HandedFileLine]>,
}

impl CopyView {
    #[must_use]
    pub fn owned_bytes(&self) -> usize {
        let mut size = size_of::<Self>()
            .saturating_add(self.branch.len())
            .saturating_add(size_of_val(self.conflicts.as_ref()))
            .saturating_add(size_of_val(self.asks.as_ref()))
            .saturating_add(size_of_val(self.exits.as_ref()))
            .saturating_add(size_of_val(self.offers.as_ref()))
            .saturating_add(size_of_val(self.started.as_ref()))
            .saturating_add(size_of_val(self.sent_files.as_ref()))
            .saturating_add(size_of_val(self.handed_files.as_ref()));
        for file in &self.sent_files {
            size = size.saturating_add(file.name.len());
        }
        for file in &self.handed_files {
            size = size.saturating_add(file.name.len());
        }
        for work in &self.started {
            size =
                size.saturating_add(work.way.len()).saturating_add(work.state.len()).saturating_add(work.title.len());
        }
        for path in &self.conflicts {
            size = size.saturating_add(path.len());
        }
        for offer in self.offer.iter().chain(self.offers.iter()) {
            size = size.saturating_add(offer.title.len());
            if let Some(prompt) = &offer.prompt {
                size = size.saturating_add(prompt.len());
            }
            if let Some(way) = &offer.way {
                size = size.saturating_add(way.len());
            }
        }
        if let Some(change) = &self.change {
            size = size.saturating_add(change.state.len());
        }
        for ask in &self.asks {
            size = size.saturating_add(ask.words.len());
        }
        for exit in &self.exits {
            size = size
                .saturating_add(exit.name.len())
                .saturating_add(exit.headline.len())
                .saturating_add(size_of_val(exit.takes.as_ref()));
            if let Some(line) = &exit.line {
                size = size.saturating_add(line.len());
            }
        }
        if let Some(holding) = &self.repair_holding
            && let crate::HoldingState::Deferred { words, .. } = &holding.state
        {
            size = size.saturating_add(words.len());
        }
        size
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyExitView {
    pub name: Box<[u8]>,
    pub kind: CopyExitKind,
    pub headline: Box<[u8]>,
    pub line: Option<Box<[u8]>>,
    pub takes: Box<[CopyExitTake]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyExitKind {
    Landing,
    Delegate,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyExitTake {
    Diff,
    Branch,
    Words,
    Documents,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyState {
    Pairing,
    Paused,
    AsksYou,
    Landing,
    Landed,
    Closed,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopySaveView {
    pub at: Wall,
    pub outcome: CopySaveOutcome,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopySaveOutcome {
    Conflicted,
    Explained,
    Landed,
    Moved,
    Failed,
    Refused,
    Unchanged,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyOfferView {
    pub goals: Box<[OfferGoal]>,
    pub number: u32,
    pub commit: Commit,
    pub documents: Option<Commit>,
    pub title: Box<[u8]>,
    pub saves_after: u32,
    pub prompt: Option<Box<[u8]>>,
    pub way: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyChangeView {
    pub task: u64,
    pub state: Box<[u8]>,
    pub applying_repair: Option<u32>,
}

/// The copy's accepted repair, before or after its finish job applies it (domain/copies/offers.md, 5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyRepairProgress {
    pub change: u64,
    pub offer: u32,
    pub applying: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyStartedView {
    pub offer: u32,
    pub way: Box<[u8]>,
    pub task: u64,
    pub state: Box<[u8]>,
    pub milestone: Option<CopyWorkMilestone>,
    pub reds: Box<[CopyWorkRed]>,
    pub questions: Box<[CopyWorkQuestion]>,
    pub answered: u32,
    pub cut: bool,
    pub title: Box<[u8]>,
}

impl CopyStartedView {
    fn owned_bytes(&self) -> usize {
        let mut size = self
            .way
            .len()
            .saturating_add(self.state.len())
            .saturating_add(self.title.len())
            .saturating_add(size_of_val(self.reds.as_ref()))
            .saturating_add(size_of_val(self.questions.as_ref()));
        for red in &self.reds {
            size = size.saturating_add(red.key.len());
        }
        size
    }
}

pub const COPY_WORK_REDS: u32 = 1024;
pub const COPY_WORK_QUESTIONS: u32 = 128;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyWorkMilestone {
    pub goals: u32,
    pub landed: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyWorkRed {
    pub goal: u64,
    pub key: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyWorkQuestion {
    pub task: u64,
    pub number: u64,
    pub card: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyAsk {
    pub task: u64,
    pub revision: u64,
    pub words: Box<[u8]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyRecord {
    pub task: u64,
    pub repository: u64,
    pub base: Commit,
    pub copy_head: Commit,
    pub offer_head: Commit,
    pub saved: Option<CopySave>,
    pub next_offer: u32,
    /// The latest landing offer, including the single offer of an older layout.
    pub offer: Option<CopyOffer>,
    pub offers: Box<[CopyExitOffer]>,
    pub older_offers: Box<[OlderOffer]>,
    /// Before this number the old layout kept no way history. Zero means not initialized.
    pub tracked_from: u32,
    pub change: Option<CopyChange>,
    pub due: Option<CopyDue>,
    pub conflicts: Box<[Box<[u8]>]>,
    /// Kept in the stored layout; copy views read jig's holds instead.
    pub asks: Box<[u64]>,
    pub saves_after: u32,
    pub turn: Option<CopyTurn>,
    /// The files item named by `turn`, retained for a reattached attempt.
    pub turn_files: Option<Box<[u64]>>,
    pub turn_from: Option<Commit>,
    pub milestones: Box<[MilestoneStart]>,
    /// Number of work lines sent, including those jig refused to hold.
    pub work_lines: u64,
    pub repair_holding: Option<CopyHolding>,
    /// Last number given to a sent file, including those still waiting.
    pub sent_files: u64,
    /// Last number given to a kept handed file.
    pub handed_files: u64,
    /// Files recorded as sent, newest last (temper/docs/design/domain/copies/files.md, 3.5).
    pub sent: Box<[SentFile]>,
}

/// Waiting or incoming file metadata (temper/docs/design/domain/copies/files.md, 3.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct WaitingFileRecord {
    pub task: u64,
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub started: u64,
    pub received: u32,
    pub admitted: Option<u64>,
    pub holding: Option<CopyHolding>,
}

/// Handed file metadata (temper/docs/design/domain/copies/files.md, 4.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HandedFileRecord {
    pub task: u64,
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub attempt: u64,
    pub at: u64,
    pub received: u32,
}

/// One row of file bytes; its identity is in the key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ChatFilePiece {
    pub bytes: Box<[u8]>,
}

/// A file that reached a workspace, without its bytes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SentFile {
    pub number: u64,
    pub name: Box<[u8]>,
    pub size: u32,
    pub sha256: [u8; 32],
    pub at: u64,
    pub attempt: u64,
}

/// A copy holding reuses the finding's state, and keeps the original line for retries
/// (temper/docs/design/domain/copies/holdings.md, 2 and 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyHolding {
    pub holding: FindingHolding,
    pub line: Box<[u8]>,
}

impl CopyHolding {
    #[must_use]
    pub fn view(&self) -> Option<HoldingView> {
        if self.holding.state == crate::HoldingState::Settled { None } else { self.holding.view() }
    }
}

pub const REPAIR_HOLDING_PREFIX: &[u8] = b"repair of change ";
pub const SENT_FILE_HOLDING_PREFIX: &[u8] = b"sent file ";
pub const UNSAVED_DOCUMENTS: &[u8] = b"unsaved documents";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CopyHoldingKind {
    Repair(u64),
    Documents,
    SentFile(u64),
}

impl CopyHoldingKind {
    #[must_use]
    pub fn subject(self) -> Box<[u8]> {
        match self {
            Self::Repair(change) => bytes::concat(&[REPAIR_HOLDING_PREFIX, Decimal::of(change).as_bytes()]),
            Self::Documents => UNSAVED_DOCUMENTS.into(),
            Self::SentFile(number) => bytes::concat(&[SENT_FILE_HOLDING_PREFIX, Decimal::of(number).as_bytes()]),
        }
    }
}

/// Keys in the forge's shared backstop page.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum HoldingOwner {
    Finding { project: u32, number: u32 },
    Copy { holder: u64, kind: CopyHoldingKind },
}

/// The way catalogue names at most this many ways in a revision.
pub const COPY_EXIT_LIMIT: u32 = 16;
pub const COPY_OFFER_HISTORY: u32 = 256;

/// Bound the unfinished accepts retained by one copy, including superseded offers.
pub const COPY_MILESTONE_LIMIT: u32 = COPY_EXIT_LIMIT;

/// The bound of the forge's unfinished accepts and their keys told to jig.
#[must_use]
pub const fn milestone_key_capacity(tasks: u32) -> u32 {
    tasks.saturating_mul(COPY_MILESTONE_LIMIT)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyExitOffer {
    pub offer: CopyOffer,
    pub saves_after: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OlderOffer {
    pub number: u32,
    pub way: Option<Box<[u8]>>,
    /// Historical slot marker, retained by the store layout; it does not identify a successor.
    pub landing: bool,
    pub started: Option<u64>,
}

impl CopyRecord {
    pub const FIRST_OFFER: u32 = 1;

    #[must_use]
    pub fn file_assignment(&self, attempt: u64) -> Option<&[u64]> {
        if self.turn?.attempt == attempt { self.turn_files.as_deref() } else { None }
    }

    /// The pinned start of the latest turn, when known (domain/copies/changes.md, 2).
    #[must_use]
    pub const fn last_turn_start(&self) -> Option<Commit> {
        self.turn_from
    }

    /// An offer's started task is a root of this chat's work (temper/docs/design/domain/copies/following.md, 2).
    #[must_use]
    pub fn started(&self, task: u64) -> bool {
        if let Some(offer) = &self.offer
            && offer.state.started() == Some(task)
        {
            return true;
        }
        for entry in &self.offers {
            if entry.offer.state.started() == Some(task) {
                return true;
            }
        }
        for entry in &self.older_offers {
            if entry.started == Some(task) {
                return true;
            }
        }
        false
    }

    #[must_use]
    #[expect(clippy::manual_find, reason = "step lookups use loops, not callbacks")]
    pub fn milestone_start(&self, offer: u32) -> Option<&MilestoneStart> {
        for start in &self.milestones {
            if start.offer == offer {
                return Some(start);
            }
        }
        None
    }

    #[must_use]
    pub fn offer(&self, number: u32) -> Option<&CopyOffer> {
        if let Some(offer) = &self.offer
            && offer.number == number
        {
            return Some(offer);
        }
        for entry in &self.offers {
            if entry.offer.number == number {
                return Some(&entry.offer);
            }
        }
        None
    }

    #[must_use]
    pub fn newest_for_way(&self, way: &[u8]) -> Option<&CopyOffer> {
        if let Some(offer) = &self.offer
            && offer.way.as_deref() == Some(way)
        {
            return Some(offer);
        }
        for entry in &self.offers {
            if entry.offer.way.as_deref() == Some(way) {
                return Some(&entry.offer);
            }
        }
        None
    }

    #[must_use]
    pub fn mutable_offer(&mut self, number: u32) -> Option<&mut CopyOffer> {
        if let Some(offer) = &mut self.offer
            && offer.number == number
        {
            return Some(offer);
        }
        for entry in &mut self.offers {
            if entry.offer.number == number {
                return Some(&mut entry.offer);
            }
        }
        None
    }

    #[must_use]
    pub fn new(task: u64, repository: u64, base: Commit) -> Self {
        Self {
            task,
            repository,
            base,
            copy_head: base,
            offer_head: base,
            saved: None,
            next_offer: Self::FIRST_OFFER,
            offer: None,
            offers: Box::default(),
            older_offers: Box::default(),
            tracked_from: 0,
            change: None,
            due: None,
            conflicts: Box::new([]),
            asks: Box::new([]),
            saves_after: 0,
            turn: None,
            turn_files: None,
            turn_from: None,
            milestones: Box::default(),
            work_lines: 0,
            repair_holding: None,
            sent_files: 0,
            handed_files: 0,
            sent: Box::default(),
        }
    }
}

/// A multi-act accept's checkpoint (temper/docs/design/domain/copies/offers.md, 3.3–3.4).
/// The accepting party's key and the saved progress name the next act.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MilestoneStart {
    pub offer: u32,
    pub project: u32,
    pub person: u64,
    /// The core's numbered session, never its credential.
    pub sign_in: u64,
    pub key: [u8; 16],
    pub digest: [u8; 32],
    /// None means `AsAllowed`.
    pub budget: Option<u64>,
    pub milestone: u64,
    pub way: Box<[u8]>,
    pub after: Option<u64>,
    pub documents: Option<Commit>,
    pub goals: Box<[OfferGoal]>,
    pub made: Box<[u64]>,
    /// Set before issuing the compensating Cancel.
    pub refusal: Option<Box<[u8]>>,
    /// A landing selected by this accept, distinct from an incidental wait in `after`.
    pub landing: Option<u64>,
}

impl MilestoneStart {
    /// A preliminary landing has been linked, but the delegate root has not been made.
    #[must_use]
    pub const fn awaiting_work(&self) -> bool {
        self.landing.is_some() && self.milestone == 0
    }

    #[must_use]
    pub const fn starting_task(&self) -> u64 {
        if self.milestone != 0 {
            self.milestone
        } else if let Some(task) = self.landing {
            task
        } else {
            0
        }
    }

    #[must_use]
    pub const fn dependency(&self) -> Option<u64> {
        if self.landing.is_some() { self.landing } else { self.after }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopySave {
    pub at: Wall,
    pub outcome: CopyLanding,
}

impl CopySave {
    #[must_use]
    pub fn view(&self) -> CopySaveView {
        let outcome = match self.outcome {
            CopyLanding::Conflicted { .. } => CopySaveOutcome::Conflicted,
            CopyLanding::Explained(_) => CopySaveOutcome::Explained,
            CopyLanding::Landed { .. } => CopySaveOutcome::Landed,
            CopyLanding::Moved => CopySaveOutcome::Moved,
            CopyLanding::Failed => CopySaveOutcome::Failed,
            CopyLanding::Refused => CopySaveOutcome::Refused,
            CopyLanding::Unchanged => CopySaveOutcome::Unchanged,
        };
        CopySaveView { at: self.at, outcome }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CopyLanding {
    Conflicted { files: Box<[Box<[u8]>]> },
    Explained(CopyPushFailure),
    Landed { commit: Commit },
    Moved,
    Failed,
    Refused,
    Unchanged,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyPushFailure {
    pub repository: Option<u32>,
    pub reason: CopyPushReason,
    pub diagnostic: CopyDiagnostic,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyPushReason {
    MissingRepository,
    MissingBranch,
    MissingCommit,
    Refused,
    Unreachable,
    Broken,
    TimedOut,
    Cancelled,
    Unavailable,
    Busy,
    TooLarge,
    Nothing,
    Unknown,
    /// GitHub refused a push touching workflows without the App permission.
    Workflows,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyDiagnostic {
    pub output: Box<[u8]>,
    pub cut: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FinishHook {
    Same,
    Other,
    None,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OfferFacts {
    pub wake: bool,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub finish: FinishHook,
    /// The exit named by the agent, if any.
    pub way: Option<Box<[u8]>>,
    /// The checked tree's deliver object id, in lowercase hexadecimal.
    pub hook: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyOffer {
    pub wake: bool,
    pub landing: Option<OfferLanding>,
    pub kept_at: Wall,
    pub goals: Box<[OfferGoal]>,
    pub documents: Option<Commit>,
    pub number: u32,
    pub commit: Commit,
    pub base: Commit,
    pub finish: FinishHook,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub repairs: Option<CopyRepair>,
    pub state: CopyOfferState,
    /// A nameless stored offer is readable by the registry but is not an exit.
    pub way: Option<Box<[u8]>>,
    pub revision: u64,
    pub recipe: Box<[u8]>,
    pub recipe_digest: Option<[u8; 32]>,
    pub spend: Option<u64>,
    pub prompt: Box<[u8]>,
    pub hook: Option<Box<[u8]>>,
}

impl CopyOffer {
    /// The one name carried over until the development deployment has passed the rename.
    #[must_use]
    pub fn renamed_delegate(&self) -> Option<&'static [u8]> {
        if self.recipe_digest.is_some() && self.way.as_deref() == Some(b"hand-it-over") {
            Some(b"change")
        } else {
            None
        }
    }
}

/// The project's landing exit, pinned alongside the work that follows it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OfferLanding {
    pub way: Box<[u8]>,
    pub recipe: Box<[u8]>,
    pub spend: Option<u64>,
}

/// A milestone's goal, with its budget resolved at offer admission.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OfferGoal {
    pub name: Box<[u8]>,
    pub title: Box<[u8]>,
    pub after: Box<[Box<[u8]>]>,
    pub budget: u64,
    /// The file's budget line; none if the goal did not give one.
    pub budget_line: Option<u32>,
    pub words: Box<[u8]>,
}

/// The admitted creation remembers the offer it judged, not the ref's later head.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HandedOffer {
    pub holder: u64,
    pub repository: u64,
    pub offer: CopyOffer,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyOfferState {
    Standing,
    Superseded,
    Landed,
    Retired,
    Started { task: u64 },
    Starting { task: u64 },
}

impl CopyOfferState {
    #[must_use]
    pub const fn started(self) -> Option<u64> {
        match self {
            Self::Started { task } => Some(task),
            Self::Standing | Self::Superseded | Self::Landed | Self::Retired | Self::Starting { .. } => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyRepair {
    pub change: u64,
    pub head: Commit,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyChange {
    /// When the linked change took the offer, if it asked to wake the chat.
    pub wake: Option<Wall>,
    pub task: u64,
    pub offer: u32,
    pub landed: bool,
    pub onto: Option<Commit>,
    pub commit: Option<Commit>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CopyDue {
    Replay { from: Commit, onto: Commit },
    Repair { change: u64, head: Commit },
}

/// An accepted repair offer, pinned independently of later offers and turns.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyUpdate {
    pub wake: bool,
    pub holder: u64,
    pub number: u32,
    pub head: Commit,
    pub commit: Commit,
    pub base: Commit,
    pub hook: bool,
    /// A stale lease needs a fresh read of the destination before asking again.
    pub readback: bool,
}

/// The landing's attributed failure and the distinct head the copy must repair
/// (temper/docs/design/domain/copies/offers.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyLandingRepair {
    pub head: Commit,
    pub handed: temper_engine_domain_forge_change::Handed,
    pub run: Option<u64>,
    pub regate: Option<crate::Regate>,
    pub words: Box<[u8]>,
}

/// Start selected for the writer, independent of subsequent changes to `due`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyTurn {
    pub attempt: u64,
    pub start: Option<CopyDue>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CopyWrite {
    Offer {
        base: Commit,
        facts: OfferFacts,
        repairs: Option<CopyRepair>,
        exit: Option<Box<OfferExit>>,
        number: Option<u32>,
    },
    Rewind {
        from: Commit,
        onto: Commit,
    },
}

/// The offer named by the admission, whether new or already standing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OfferAdmission {
    pub number: u32,
    pub way: Option<Box<[u8]>>,
    pub standing: bool,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct CopyPush {
    pub offer: Option<OfferFacts>,
    pub rewind: bool,
    /// Resolved by the engine at admission, never supplied by the worker.
    pub exit: Option<Box<OfferExit>>,
}

/// The exit as read when the checked delivery's write was admitted.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OfferExit {
    pub landing: Option<OfferLanding>,
    pub goals: Box<[OfferGoal]>,
    pub way: Box<[u8]>,
    pub revision: u64,
    pub recipe: Box<[u8]>,
    pub recipe_digest: Option<[u8; 32]>,
    pub spend: Option<u64>,
    pub prompt: Box<[u8]>,
    /// The admission catalogue, used to make room if ways have changed.
    pub offered_ways: Box<[Box<[u8]>]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopySaved {
    pub tag: u64,
    pub outcome: CopyLanding,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyReplayed {
    pub tag: u64,
    pub conflicts: Box<[Box<[u8]>]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct CopyWork {
    pub saved: Box<[CopySaved]>,
    pub replayed: Box<[CopyReplayed]>,
    pub unhanded: Box<[Unhanded]>,
    pub unhanded_more: u32,
}

/// An entry still in the chat's hand directory (temper/docs/design/domain/copies/files.md, 4.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Unhanded {
    pub name: Box<[u8]>,
    pub why: Unhand,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Unhand {
    NotRegular,
    Name,
    TooLarge,
    PastTurn,
    Unreadable,
    Refused { words: Box<[u8]> },
    Unanswered,
}
