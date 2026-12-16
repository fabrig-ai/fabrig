//! Top-owned state and coherent current facts (domain/landing.md, 1–4, and domain/landing-prepare.md, 1, and domain/landing-proof.md, 1–2, and domain/landing-turn.md, 1–2, and domain/landing.md, 10).
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

use crate::Verdict;

/// A forge object id: 32 bytes, a SHA-1 one padded.
pub type Commit = [u8; 32];
/// A failing case (domain/landing-search-by-test.md, 10).
pub type TestId = Box<[u8]>;
/// A gate's key (domain/landing-proof.md, 1.1).
pub type Key = [u8; 32];
/// Bound of a branch-name-safe gate or after-landing tier name.
pub const CHECK_NAME_BYTES: usize = 32;
/// Bound of a workflow file name.
pub const WORKFLOW_BYTES: usize = 255;

/// A repository's forge number and forge id.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Repository {
    pub forge: u16,
    pub repository: u32,
}

/// A repository's test gate (domain/landing.md, 13.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Gate {
    /// Unique branch-name-safe final segment of `temper/gate/<name>`.
    pub name: Box<[u8]>,
    /// The workflow file as named by dispatch.
    pub workflow: Box<[u8]>,
    /// Path prefixes of whole segments, never patterns.
    pub ignored: Box<[Box<[u8]>]>,
    pub blocking: bool,
    /// Include the round’s base in the key and dispatch inputs.
    pub base: bool,
    pub report: Option<GateReport>,
}

/// A failed gate's report and repair labels (temper/docs/design/domain/landing-search-by-test.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GateReport {
    pub artifact: Box<[u8]>,
    pub format: temper_engine_domain_forge_tiers::Format,
    pub fuzzy: Option<Box<[u8]>>,
    pub matched: Option<Box<[u8]>>,
    pub rest: Option<Box<[u8]>>,
}

/// The project's landing settings needed by the policy.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Project {
    pub gate_retries: u32,
    pub gate_timeout: Duration,
}
impl Project {
    pub const DEFAULT: Self = Self { gate_retries: 2, gate_timeout: Duration::from_millis(3_600_000) };
}

/// Whether a fact holds, as for a change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Status {
    Unknown,
    Pending,
    Passed,
    Failed,
}

/// A landing's committed place (domain/landing.md, 3, and domain/landing-prepare.md, 1, and domain/landing-proof.md, 1–2, and domain/landing-turn.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Phase {
    Waiting,
    Preparing,
    Proving,
    Proved { at: Wall },
    Turn { at: Wall },
    Landed,
    Held { was: Box<Phase>, why: Hold },
    Cancelled,
}

/// Why a release is needed (domain/landing-proof.md, 2.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hold {
    Faults {
        member: u16,
        gate: u16,
    },
    Prepare,
    Read,
    Record {
        member: u16,
    },
    Timeout {
        member: u16,
        gate: u16,
        run: u64,
    },
    Turn,
    Claimed {
        change: u64,
    },
    Cleanup,
    /// The check failed after something landed.
    Stuck(Stuck),
}

/// What fails a live landing's check (temper/docs/design/domain/landing-liveness.md, 2.1 and 3.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stuck {
    /// An active member whose task is held, or, `held` false, closing, ended or gone.
    Member { change: u64, held: bool, party: Option<u64> },
    /// Another live landing holds its train.
    Train { landing: u64 },
    /// Its wait names no wake that can come.
    Wake { on: Awaited },
}

/// One gate's proof at a member's candidate (domain/landing-proof.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Proof {
    Unkeyed,
    Keyed { key: Key },
    Dispatched { key: Key, try_: u16 },
    Passed { key: Key },
    Failed { key: Key },
}

/// What this landing has asked to post on the candidate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Posted {
    Nothing,
    Pending,
    Verdict,
    /// A probe by test posts only a failed receipt, including after its verdict.
    ByTest,
}

/// One gate's proof and posting, owned by the top.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GateProof {
    pub proof: Proof,
    pub posted: Posted,
    /// Runner faults for this key, against `gate_retries`.
    pub faults: u32,
}

/// One change into one repository (domain/landing.md, 4.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent per-member effect and judgement receipts")]
pub struct Member {
    /// Last formed round; absent on rows upgraded from before landing history.
    pub round: Option<u16>,
    pub change: u64,
    pub repository: Repository,
    pub pull: Option<u64>,
    /// Head and main from which the candidate was prepared.
    pub head: Option<Commit>,
    pub base: Option<Commit>,
    pub candidate: Option<Commit>,
    pub settled: Option<Settlement>,
    /// One per repository gate, in configuration order.
    pub gates: Box<[GateProof]>,
    /// Preparation last asked of the change.
    pub asked: Option<u16>,
    /// Main's commit once landed: the candidate.
    pub landed: Option<Commit>,
    pub left: Option<Leave>,
    pub unit: u16,
    pub branch: Box<[u8]>,
    pub combined: Option<Combine>,
    pub recorded: bool,
    pub told: bool,
    pub judging: bool,
    /// The leave decision has been emitted, including for cascaded leaves.
    pub leave_told: bool,
}

/// Why a member leaves, retaining its first-ready time (domain/landing.md, 4.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Leave {
    Conflict,
    HeadMoved { head: Commit },
    Cancelled,
    Held,
    Refused { gate: u64 },
    Failed { gate: u16, run: u64 },
    EarlierConflict,
    Unit { change: u64 },
    Dependency { change: u64 },
    Blamed { gate: u16, run: u64, red: Commit, green: Commit },
    TemperDir { red: Commit, green: Commit },
}

/// The top-owned landing task record (domain/landing.md, 12).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Landing {
    /// Last member to leave, in stack order within a decision (landing-history.md, 3.3).
    pub last_left: Option<u16>,
    pub searched: Option<Searched>,
    pub task: u64,
    pub project: u32,
    pub phase: Phase,
    /// Upstream first: a member follows every member it depends on (domain/landing.md, 4.1, domain/landing-turn.md, 1).
    pub members: Box<[Member]>,
    /// Candidates' preparation, counted from 1.
    pub preparation: u16,
    pub stale_proofs: u32,
    /// The train's landing branch (domain/landing-turn.md, 2, domain/landing.md, 12).
    pub branch: Box<[u8]>,
    pub round: Round,
    /// Kept across rounds, which a stale end re-forms (domain/landing-preparing.md, 5).
    pub last_prepare: Option<LastPrepare>,
}

/// The round's prepare last asked, and how often in a row (domain/landing-preparing.md, 5).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LastPrepare {
    pub member: u16,
    pub head: Commit,
    pub main: Commit,
    /// Positions of the members it prepares, upstream first.
    pub suffix: Box<[u16]>,
    /// 1, or 2 once asked again.
    pub asks: u16,
    /// Kept by the step that read its absence: no second ask before it.
    pub again: Option<Wall>,
}

/// A round's own branch, preparation and pull request (domain/landing-prepare.md, 1.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Round {
    pub branch: Box<[u8]>,
    pub pull: Option<u64>,
    pub upstream: Option<Commit>,
    /// One-member execution's projection, retained for the top's single-member views.
    pub combined: Option<Combine>,
    pub recorded: bool,
    pub told: bool,
    pub judging: bool,
    pub ending: Option<RoundEnd>,
    pub failure: Box<[u8]>,
    /// A cleanup refusal, kept before the outbox entry is retired.
    pub cleanup: Option<Box<[u8]>>,
    /// Merge effects asked in this round, bounded by the client's write attempts.
    pub merges: u32,
    /// First branch to delete when the round ends unlanded.
    pub changed: Option<u16>,
    pub search: Option<Search>,
}
/// Observed unit boundaries, numbered by members from 1; 0 is the base.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Search {
    pub green: u16,
    pub red: u16,
    pub tests: SearchTests,
}

/// How this round probes (domain/landing-search-by-test.md, 10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum SearchTests {
    Whole,
    ByTest { gates: Box<[Option<Box<[TestId]>>]>, probed: Box<[Probed]> },
    WholeAgain,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Probed {
    pub member: u16,
    pub gate: u16,
    pub run: u64,
    pub passed: bool,
}
/// Search context kept until the next round opens (domain/landing-search-by-test.md, 8).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Searched {
    pub red: Commit,
    pub green: Option<Commit>,
    pub changes: Box<[u64]>,
}

impl Round {
    #[must_use]
    pub fn new(branch: Box<[u8]>) -> Self {
        Self {
            branch,
            pull: None,
            upstream: None,
            combined: None,
            recorded: false,
            told: false,
            judging: false,
            ending: None,
            failure: Box::new([]),
            cleanup: None,
            merges: 0,
            changed: None,
            search: None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Combine {
    Merge,
    Squash,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RoundEnd {
    Cut,
    Stale,
    Leave,
    Conflict,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preparation {
    /// No prepare job for the unprepared suffix has been admitted.
    Absent,
    /// An admitted prepare ended; its prefixes or retained report may still be read.
    Idle,
    Running,
    Conflict,
    Failed,
}

/// A prepare job's outcome for a member (domain/landing-prepare.md, 1.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Outcome {
    Combined,
    Conflict,
    EarlierConflict,
}

/// A conflict the prepare job's hooks settled in the stack (domain/landing-prepare.md, 1.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Settlement {
    /// Whether the conflict was with an earlier member alone.
    pub earlier: bool,
    /// Zero means the prefix was taken without the job's report and the files are unknown.
    pub count: u32,
    /// Up to eight paths, in report order.
    pub files: Box<[Box<[u8]>]>,
    /// The report or the engine cut the sample.
    pub cut: bool,
}

/// Why the hooks left a conflict (protocol/tooling.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HooksLeft {
    Left,
    None,
    Failed,
    Time,
    Deadline,
}

/// Current dispatch of this key. The top follows the current try, clearing
/// its old run when committing a retry (domain/landing-proof.md, 2.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Flight {
    None,
    Mine {
        run: Option<Verdict>,
    },
    /// The owned check ended without a verdict or a runner fact.
    Broke,
    Other,
}

/// Current facts for the gate at this candidate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GateFacts {
    /// From the repository's configured gate at this position.
    pub blocking: bool,
    pub retries: Option<u8>,
    pub key: Option<Key>,
    /// A receipt of this key: Passed or Failed, otherwise Unknown.
    pub receipt: Status,
    pub flight: Flight,
    /// Status of this landing's most recently requested posting effect.
    pub posting: Status,
    pub expired: Option<u64>,
    pub run: u64,
}

impl GateFacts {
    pub(crate) fn retry_limit(&self, project: Project) -> u32 {
        match self.retries {
            Some(retries) => u32::from(retries),
            None => project.gate_retries,
        }
    }
}

/// Fresh facts for one member, in the landing's member order.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent member observations")]
pub struct MemberFacts {
    pub ready: bool,
    pub cancelled: bool,
    pub head: Commit,
    pub main: Commit,
    /// Whether head contains main.
    pub contains_main: Status,
    /// The train's tip contains the proved candidate (domain/landing-turn.md, 1).
    pub contains_candidate: Status,
    pub asked: bool,
    /// This landing's own merge effect: Unknown until asked, then Pending,
    /// Passed when made or Failed when refused.
    pub merge: Status,
    pub merged: Option<Commit>,
    pub gates: Box<[GateFacts]>,
    pub failed: Box<[Option<Box<[TestId]>>]>,
    /// The base already contains the head.
    pub contained: Status,
    pub candidate: Option<(Commit, Combine)>,
    pub settled: Option<Settlement>,
    pub preparation: Preparation,
    pub record: Status,
    pub held: bool,
    /// Owner of the member's placed hold, when it belongs to a party.
    pub held_by: Option<u64>,
    pub judgement: Status,
    /// The member's recorded rule can add gates at the turn's fresh comparison.
    pub judge_at_turn: bool,
    pub refused: Option<u64>,
    pub outcome: Option<Outcome>,
    /// Positions of other members this member depends on.
    pub dependencies: Box<[u16]>,
    pub deleted: Status,
}

/// The round's pull request, read afresh before a send or to settle an uncertain merge (domain/landing-turn.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RoundPull {
    Unread,
    Open,
    Merged(Commit),
    Closed,
    /// No longer the pull for this round's head and base.
    Changed,
}

/// The land job's state at a turn without a pull request (domain/forge/change/direct.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Push {
    Ready,
    Running,
    Landed,
    Stale,
    Lost,
    Failed,
}

/// The coherent snapshot supplied by the top.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Facts {
    pub members: Box<[MemberFacts]>,
    pub turn_free: bool,
    pub released: bool,
    pub opened: Option<u64>,
    pub opening: Status,
    pub round_pull: RoundPull,
    /// Absent for a landing formed to use a pull request.
    pub push: Option<Push>,
    /// The last merge was a known refusal, rather than an unknown outcome.
    pub merge_refused: bool,
    pub closed: Status,
    pub preparation: Preparation,
    /// Another live landing holding this train; none for a single landing.
    pub train_holder: Option<u64>,
}

/// The candidate's gate status (domain/landing.md, 10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Posting {
    Pending,
    Ran { passed: bool },
    Received,
}

/// What holds this step (domain/landing-waits.md, 2–3).
/// Member and gate positions are counted from zero.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Awaited {
    Release,
    Ready {
        member: u16,
    },
    Turn,
    Prepare,
    Prefixes,
    Open,
    Close,
    Delete {
        member: u16,
    },
    Post {
        member: u16,
        gate: u16,
    },
    Run {
        member: u16,
        gate: u16,
    },
    Receipt {
        member: u16,
        gate: u16,
    },
    Judgement {
        member: u16,
    },
    Merge,
    Record {
        member: u16,
    },
    Ancestry {
        member: u16,
    },
    /// An incomplete fact read in the top; the policy never decides this wait.
    Read,
}

/// One thing due in this snapshot, as for a change.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Decision {
    None,
    Wait {
        until: Option<Wall>,
        on: Awaited,
    },
    /// Stack from `main`, the round's base or the last kept prefix, starting at `member`.
    Prepare {
        member: u16,
        head: Commit,
        main: Commit,
    },
    Key {
        member: u16,
        gate: u16,
        candidate: Commit,
    },
    Dispatch {
        member: u16,
        gate: u16,
        key: Key,
        try_: u16,
    },
    Retry {
        member: u16,
        gate: u16,
        key: Key,
        try_: u16,
    },
    Post {
        member: u16,
        gate: u16,
        posting: Posting,
    },
    Repair {
        member: u16,
        gate: u16,
    },
    Proved,
    Merge {
        member: u16,
        candidate: Commit,
    },
    /// Push the proved prefix, leased on the base read in this turn.
    Push {
        member: u16,
        candidate: Commit,
        base: Commit,
    },
    Stale,
    Finish,
    Cancel,
    Hold(Hold),
    Open,
    Record {
        member: u16,
        prefix: Commit,
    },
    Landed {
        member: u16,
        prefix: Commit,
    },
    Close,
    Delete {
        member: u16,
    },
    Resolve {
        member: u16,
        base: Commit,
    },
    Leave {
        member: u16,
        why: Leave,
    },
    Judge {
        member: u16,
    },
    /// The check failed before anything landed; the root cancels the task with this cause.
    End(Stuck),
}

/// State to commit atomically with the decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Stepped {
    pub landing: Landing,
    pub decision: Decision,
}

/// Admission bounds and the run polling interval.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    pub members: u32,
    pub gates: u32,
    pub poll: Duration,
    pub tests_bytes: u32,
    pub write_attempts: u32,
}
