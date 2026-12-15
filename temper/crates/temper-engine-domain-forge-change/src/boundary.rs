//! Values owned by the connector top and passed to the change policy
//! (domain/forge/change/README.md and domain/forge/queues.md and domain/forge/updates.md, section 1).
//!
//! The top keeps `Change`, including its pending phase, counters and clean
//! predecessor heads. This module keeps nothing and knows no API tokens.
//! `Facts` and `Heard` form a current snapshot, not a wake event.
use alloc::boxed::Box;
use skein_lib::{Duration, Wall};

/// A forge commit identifier, translated at the connector top.
pub type Commit = [u8; 32];

/// What a close job measures (temper/docs/design/domain/forge/change/repairs-releases.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CloseAt {
    pub branch: Commit,
    pub landing: Commit,
    pub asked: bool,
    pub refused: Option<CloseRefused>,
    pub outdated: Option<CloseOutdated>,
}

impl CloseAt {
    #[must_use]
    pub const fn failed_cause(self) -> Cause {
        match self.refused {
            Some(_) => Cause::CloseRefused,
            None => Cause::Failed,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CloseRefused {
    pub counts: Option<Commit>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CloseOutdated {
    Window,
    Ancestry,
}

/// The status of a fact or requirement at the named head.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Status {
    /// No answer has been observed.
    Unknown,
    /// The answer remains in flight.
    Pending,
    /// The requirement holds.
    Passed,
    /// The requirement failed.
    Failed,
}

/// Whether a gate needs the current head or accepts clean predecessors.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Freshness {
    /// The verdict must name the current head.
    Exact,
    /// A verdict at a clean predecessor head remains valid.
    Clean,
}

/// How the top obtains a gate verdict.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GateKind {
    /// An agent reviews the change.
    Agent,
    /// A person approves the change.
    Person,
    /// A configured check supplies a verdict.
    Check,
    /// The follow workflow dispatched by the change itself.
    Follow,
}

/// The follow gate is outside the configured gates' u32 namespace.
pub const FOLLOW_CHECK_GATE: u64 = u64::MAX;

/// One gate the change or its project asks for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Gate {
    pub number: u64,
    pub kind: GateKind,
    pub blocking: bool,
    pub freshness: Freshness,
    pub eager: bool,
}

/// A gate's verdict at its head and asked spec revision
/// (temper/docs/design/domain/forge/change/gates.md, 1, Valid at a spec revision).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GateReport {
    pub number: u64,
    pub head: Commit,
    pub status: Status,
    pub revision: u64,
}

impl GateReport {
    /// Only agent reviews judge a spec revision; approvals and checks keep their validity.
    #[must_use]
    pub fn at_revision(self, kind: GateKind, revision: u64) -> bool {
        kind != GateKind::Agent || self.revision == revision
    }
}

/// Failures to obtain a gate's verdict at the change's last head.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GateFailure {
    pub number: u64,
    pub count: u32,
}

/// Why a repair delegate is needed.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Repair {
    /// CI failed on the change's head.
    Ci,
    /// A blocking gate requested changes.
    Gate(u64),
    /// CI failed after a clean update from the base.
    Semantic,
    /// A landing's gate failed at its candidate (domain/landing-proof.md, 2.3).
    Landing { gate: u16 },
    /// A person's request for changes on the forge, at the head they reviewed (domain/forge/change/gates.md, 1).
    Review { head: Commit },
    /// Temper’s own check found faults in `.temper/` at this head.
    TemperDir { head: Commit },
    /// The failed prefix pins its receipt; a blamed unit also keeps the green context (domain/landing-search.md, 7).
    LandingAt { gate: u16, candidate: Commit, below: Option<Below>, settled: Option<Settlement> },
    /// A project owner's request for changes in temper, at the head they answered for.
    Owner { head: Commit },
    /// A rule approver asked for changes in temper at this head (domain/forge/change/direct.md, 5).
    Approval { head: Commit },
}

impl Repair {
    /// Whether the repair was prompted by CI failing at the change's head.
    #[must_use]
    pub fn ci(&self) -> bool {
        match self {
            Self::Ci | Self::Semantic => true,
            Self::Gate(_)
            | Self::Review { .. }
            | Self::TemperDir { .. }
            | Self::Owner { .. }
            | Self::Approval { .. }
            | Self::Landing { .. }
            | Self::LandingAt { .. } => false,
        }
    }
}

/// The green context of a blamed unit (domain/landing-search.md, 7; landing-search-by-test.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Below {
    pub green: Commit,
    /// Members in stack order, followed by empty slots.
    pub changes: [Option<Landed>; 4],
    /// The boundary was found by selected tests rather than whole gates.
    pub by_test: bool,
    /// The blamed unit was the round's top.
    pub top: bool,
}

/// The change's own conflict settled by hooks in the stack (domain/landing-search.md, 7).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Settlement {
    pub earlier: bool,
    /// Zero means the report did not name the files.
    pub count: u32,
    pub files: Box<[Box<[u8]>]>,
    pub cut: bool,
}

/// A change landing in the green prefix, in stack order (domain/landing-search.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Landed {
    pub change: u64,
    pub pull: u64,
}

/// The part of a change's authority its next delegate needs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AuthorityLack {
    Tasks,
    Depth,
    Spend,
}

/// The amendment and release coordinates at the authority decision.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AuthorityRecovery {
    pub task: u64,
    pub spec: u64,
    pub hold: u64,
    pub tasks: u64,
}

/// A precise, durable authority hold (domain/forge/change/repairs.md).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AuthorityHold {
    pub recovery: AuthorityRecovery,
    pub lack: AuthorityLack,
    pub had: u64,
    pub released: bool,
}

/// Why a change is held for its requester or a person.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cause {
    /// A forge wait exceeded its stall bound.
    Stalled,
    /// Another repair would exceed the configured bound.
    Repairs,
    /// CI's runner exhausted its re-runs without judging the head.
    Runner,
    /// An unchanged repair's one check failed again or could not be made.
    RedStands,
    /// Another conflict resolution would exceed its bound.
    Resolutions,
    /// Another mechanical update would exceed its bound.
    Updates,
    /// The held branch moved outside its writer.
    BranchMoved,
    /// The held branch disappeared.
    BranchMissing,
    /// The pull request closed without a merge.
    PullClosed,
    /// The pull request was retargeted.
    Retargeted,
    /// A delegate or effect failed permanently.
    Failed,
    /// A person rejected a required gate.
    Rejected,
    /// A close check judged the goal's branch and refused it.
    CloseRefused,
    /// The next delegate is beyond the change's remaining authority.
    Authority(AuthorityHold),
    /// Another question would exceed the change's bound.
    Questions,
    /// The copy’s live holder supplies the repair.
    Copy { holder: u64 },
    /// The landing base gained `.goal/` after the goal began.
    GoalBase,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bound,
    Forge,
    Judgement,
    Failure,
}

impl Cause {
    #[must_use]
    pub const fn kind(self) -> Kind {
        match self {
            Self::Stalled
            | Self::Repairs
            | Self::Runner
            | Self::Resolutions
            | Self::Updates
            | Self::Authority(_)
            | Self::Questions => Kind::Bound,
            Self::BranchMoved | Self::BranchMissing | Self::PullClosed | Self::Retargeted => Kind::Forge,
            Self::RedStands | Self::Rejected | Self::CloseRefused | Self::Copy { .. } | Self::GoalBase => {
                Kind::Judgement
            }
            Self::Failed => Kind::Failure,
        }
    }
}

/// The single record retained with a held change (temper/docs/design/domain/forge/change/repairs-releases.md, 2).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hold {
    pub cause: Cause,
    pub since: Wall,
    pub words: Box<[u8]>,
    pub judged: Option<Judged>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Judged {
    pub head: Commit,
    pub spec: u64,
}

impl Hold {
    #[must_use]
    pub fn new(cause: Cause, since: Wall) -> Self {
        Self { cause, since, words: Box::new([]), judged: None }
    }
}

/// A change's committed place through verification (temper/docs/design/domain/after-landing.md, 6).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum State {
    /// Make the kept pushed head ours (temper/docs/design/domain/forge/change/opened.md, 4).
    Taking { requested: bool },
    /// A producing delegate has yet to push the branch.
    Producing { requested: bool },
    /// A pushed branch needs a pull request.
    Opening { requested: bool },
    /// A released change is recreating its deleted branch.
    Recreating { head: Commit },
    /// A released change is reopening or retargeting its pull request.
    Reopening { requested: bool, retarget: bool },
    /// CI is read on the pushed head.
    Checking { head: Commit },
    /// Required gates are sought on the checked head.
    Gating { head: Commit, asked: Box<[u64]> },
    /// Ready at `head`: its landing prepares, proves and lands it (domain/landing.md, 3).
    Ready { head: Commit, ready_since: Wall },
    /// The prepare's rebase onto `main` is outstanding (domain/landing-prepare.md, 1.2).
    Preparing { from: Commit, main: Commit, ready_since: Wall },
    /// CI failed; cancelled gate delegates must end before repair is funded.
    CancellingGates { head: Commit },
    /// The change is ready, waiting its turn.
    Queued { head: Commit, ready_since: Wall },
    /// The change owns the queue through an update and landing.
    First { head: Commit, ready_since: Wall },
    /// A mechanical update of the branch is outstanding.
    Updating { from: Commit, base: Commit, ready_since: Wall },
    /// A conflict keeps this base until every pushing child has ended.
    WaitingProducer { base: Commit },
    /// A conflict resolution delegate is outstanding.
    Resolving { requested: bool, base: Commit },
    /// A repair delegate is outstanding.
    Repairing { requested: bool, why: Repair },
    /// A released copy hold waits here without starting a delegate.
    WaitingCopy { holder: u64, head: Commit, why: Repair },
    /// A merge at the named head is outstanding.
    Landing { head: Commit },
    /// Merged at this commit and verifying; `since` is when the top first saw the merge.
    Landed { merge: Commit, since: Wall },
    /// The producer concluded that the request does not apply, with no landing.
    NoChange { words: Box<[u8]> },
    /// The task ended after its outstanding effects and holdings settled.
    Ended,
    /// No write is made until a release lifts this cause.
    Held { was: Box<State>, hold: Hold },
    /// A tier blames this landing; wait for its failures to be repaired.
    Red { merge: Commit, since: Wall },
    /// Every tier following its branch cleared this landing.
    Cleared { merge: Commit },
    /// The verification bound expired or the verifying change was cancelled.
    Uncleared { merge: Commit },
    /// Blocking judgement at a landing prefix (domain/landing.md, 3, 15).
    Judging { head: Commit, ready_since: Wall, target: Judgement, asked: Box<[u64]> },
}

/// The round's review target; the change's own pull remains the repair target.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Judgement {
    pub landing: u64,
    pub round: u16,
    pub pull: u64,
    pub branch: Box<[u8]>,
    pub base: Box<[u8]>,
    pub prefix: Commit,
    /// The round's whole base-to-candidate comparison, if known. The prefix
    /// being judged can have fewer paths than the candidate being landed.
    pub rule_paths: Option<JudgedPaths>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct JudgedPaths {
    pub floor: u8,
    pub way: u8,
}

/// How the change's project lands (domain/landing.md, 1; domain/forge/change/README.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Way {
    Queue,
    Turn,
}

/// Whether a change into a branch a tier follows lives to cleared or ends at landed
/// (temper/docs/design/domain/after-landing.md, 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Wait {
    Cleared,
    Landed,
}

/// A pending dependency of the change as the top reads it each step
/// (temper/docs/design/domain/forge/change/questions.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Pending {
    pub task: u64,
    pub kind: PendingKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PendingKind {
    /// A change into the same repository and landing branch: its last checked head, if any, and
    /// whether it is itself kept by a pending dependency.
    Change { checked: Option<Commit>, kept: bool },
    /// A change into another repository: it orders the landings alone.
    Elsewhere,
    /// Anything else: no head to start from, so the producer waits for it to be done.
    Other,
}

/// One dependency's checked head a producer started from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StartedFrom {
    pub task: u64,
    pub head: Commit,
}

/// The change's early start (temper/docs/design/domain/forge/change/questions.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Early {
    /// No producer has started early.
    None,
    /// Its producer started from the landing branch's tip with these heads merged in, in order.
    Started(Box<[StartedFrom]>),
    /// Its early start is spent: refused for a conflict, or its early producer ended failed.
    Spent(Box<[StartedFrom]>),
}

/// Bounded progress for a named review (temper/docs/design/domain/forge/change/review-rounds.md, 3–4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CappedReview {
    pub number: u64,
    pub max_verdicts: u32,
    pub spent: u32,
    pub evidence: ReviewEvidence,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReviewEvidence {
    None,
    /// A valid approval or a verified final repair.
    Finished {
        revision: u64,
    },
    /// Findings at the reviewed head, not necessarily the repair's starting head.
    Repair {
        revision: u64,
        head: Commit,
    },
    /// The final repair pushed to the source of a prepared change; its new head is not yet admitted.
    Prepared {
        revision: u64,
        source: Commit,
    },
}

impl CappedReview {
    #[must_use]
    pub fn repair_head(&self, revision: u64) -> Option<Commit> {
        if let ReviewEvidence::Repair { revision: reviewed, head } = self.evidence
            && reviewed == revision
        {
            Some(head)
        } else {
            None
        }
    }
}

/// The top-owned procedure record for one change task.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Change {
    pub early: Early,
    pub task: u64,
    pub way: Way,
    pub state: State,
    /// Its hold as it became `Ended` (temper/docs/design/domain/forge/branches-closer.md, 1).
    pub ended_held: Option<Cause>,
    pub gates: Box<[Gate]>,
    pub clean: Box<[Commit]>,
    /// One bounded count per gate; cleared when the head changes or the task is released.
    pub gate_failures: Box<[GateFailure]>,
    pub capped_reviews: Box<[CappedReview]>,
    /// An admitted release awaiting a fresh snapshot; its held step may still owe readback.
    pub released: Option<Cause>,
    /// A failed resolution or merge job was retired; fresh facts decide its replacement (change/repairs.md, A release).
    pub released_resolution: bool,
    pub repairs: u32,
    pub resolutions: u32,
    pub updates: u32,
    /// The first stale refusal of the update outstanding, for its backoff.
    pub stale: Option<Wall>,
    pub since: Wall,
    /// CI's execution clock at checking (domain/forge/change/stalls.md, 2).
    pub clock: Option<crate::Clock>,
    pub ready_since: Option<Wall>,
    pub owns_turn: bool,
    pub last_head: Option<Commit>,
    /// The last delegate push whose checks passed (questions.md, 1, A checked head).
    pub last_checked: Option<Commit>,
    /// The delegate task whose checked report set `last_checked` (questions.md, 1, Who pushed it).
    pub last_checked_by: Option<u64>,
}

impl Change {
    #[must_use]
    pub fn review_capped(&self, number: u64) -> bool {
        for review in &self.capped_reviews {
            if review.number == number {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn review_finished(&self, number: u64, revision: u64, source: Commit) -> bool {
        if self.last_head != Some(source) {
            return false;
        }
        for review in &self.capped_reviews {
            if review.number == number {
                return review.evidence == (ReviewEvidence::Finished { revision });
            }
        }
        false
    }
}

/// Observed state of the change's pull request.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pull {
    /// No pull request for the branch pair was found.
    Missing,
    /// The open pull request names this head.
    Open { head: Commit },
    /// Someone closed the pull request without merging it.
    Closed,
    /// The pull request merged at this commit.
    Merged { commit: Commit },
}

/// CI observed on a specific head.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Ci {
    pub head: Commit,
    pub status: Status,
}

/// What its landing asks of the change (domain/landing.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Rebase the last known head onto the requested main tip.
    Prepare {
        head: Commit,
        main: Commit,
    },
    /// Repair a real gate failure at the candidate or a blamed unit's red prefix.
    Repair {
        gate: u16,
        candidate: Commit,
        below: Option<Below>,
        settled: Option<Settlement>,
    },
    /// The landing's prefix is on the train's branch.
    Landed {
        prefix: Commit,
    },
    /// Resolve the prepare job's conflict against this round's base.
    Resolve {
        base: Commit,
    },
    Judge(Judgement),
}

/// A landing's numbered ask (temper/docs/design/domain/landing-members.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Handed {
    pub number: u32,
    pub landing: u64,
    pub round: u16,
    pub ask: Ask,
}

/// What the top reads of the landing's verification each step
/// (temper/docs/design/domain/after-landing.md, 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Verification {
    /// No tier follows its landing branch, or it has not landed.
    Unfollowed,
    /// Some tier following its branch has not judged it yet.
    Verifying,
    /// A tier blames it and no later run has passed those failures.
    Red,
    /// Every tier following its branch cleared it.
    Cleared,
}

/// The unchanged repair's one check at the change's last head.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Recheck {
    /// No check is owed at the change's last head.
    None,
    /// Asked and not taken: a red read now is not its measurement.
    Owed,
    /// Taken: the red this step reads is its measurement.
    Taken,
}

/// Temper’s check and, when enabled, its owner sign-off at the observed head and base.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TemperDir {
    Uncovered,
    Pending,
    Update,
    Passed,
    Fault { head: Commit },
    Inherited,
    AwaitingOwner { until: Wall },
    OwnerRequested { head: Commit },
    GoalRemake { at: Commit },
    GoalBase,
}

/// Fresh forge and queue facts gathered by the top.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CopyRepairPin {
    pub number: u32,
    pub head: [u8; 32],
    pub why: Repair,
}

#[expect(clippy::struct_excessive_bools, reason = "independent root-supplied facts")]
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Facts {
    pub direct: bool,
    pub land: Option<DirectLand>,
    pub land_upstream: Option<Commit>,
    pub budgets: jig_domain_contract::settings::Budgets,
    /// The live holder of the copy that handed over this change.
    pub copy_holder: Option<u64>,
    pub copy_repair: Option<Box<CopyRepairPin>>,
    pub failed_checks: u32,
    /// Jig bars a forge-triggered release, including under a placed hold.
    pub release_blocked: bool,
    /// The producing delegate ended without a change while this hold stood.
    pub produced_nothing: Option<Box<[u8]>>,
    /// The change task's current `revisions.spec`, projected by the root.
    pub revision: u64,
    /// A fresh branch read verified the ended final repair at this named gate.
    pub verified_review_repair: Option<u64>,
    pub wait: Wait,
    /// The head selected once from the source (temper/docs/design/domain/forge/change/opened.md, 4).
    pub taken: Option<Commit>,
    /// The failed checks at `ci.head`, or Change when CI did not fail or its runs could not be read.
    pub fault: Fault,
    /// A failed check at `ci.head` names a job read at that head, and the change's forge writes a re-run.
    pub rerun: bool,
    /// Whether the landing repair's reason still resolves to a failed receipt.
    pub regate: bool,
    /// The admitted task release asks to measure the held verdict again.
    pub measure: bool,
    /// Preserve the repair reason while its CI check has only a head.
    pub semantic_recheck: bool,
    pub recheck: Recheck,
    /// The head its current repair was asked to repair, even after a push.
    pub repair_head: Option<Commit>,
    /// The writable source tip, distinct from the checked head of a prepared landing.
    pub source_head: Option<Commit>,
    /// Pending dependencies in the order of the change's dependencies.
    pub pending: Box<[Pending]>,
    pub ask: Option<Handed>,
    /// The live landing member's settled prefix, if any.
    pub settled_prefix: Option<Commit>,
    pub landing: Option<u64>,
    pub branch: Option<Commit>,
    /// The change has a title or an existing pull request (domain/forge/change/README.md, 1).
    pub titled: bool,
    pub expected_base: Commit,
    pub pull: Pull,
    pub ci: Ci,
    /// Pending CI's execution reading (domain/forge/change/stalls.md, 2).
    pub execution: Option<crate::Reading>,
    /// Outage time between the clock's last reading and this one.
    pub execution_outage: Duration,
    pub base_ci: Ci,
    pub base_tip: Commit,
    /// The base branch's tip as the step read it; `base_tip` is a preparation's pin while preparing.
    pub base_read: Commit,
    /// Whether the head contains `Updating.base` while updating, otherwise `base_tip`.
    /// The asked base remains the update's even when its landing branch moves on.
    pub contains_base: Status,
    /// Whether the landing branch's tip contains the change's head (temper/docs/design/domain/forge/change/README.md, 2).
    pub contains_head: Status,
    pub temper_dir: TemperDir,
    /// Whether the declared merge kind is within the change's delegation authority.
    pub merge_job: bool,
    /// The change's current delegate, as the forge's row keeps it (`ChangeRow::delegate`);
    /// `None` when it has none.
    pub delegate: Option<Delegate>,
    /// A catch-up's commit (`ChangeRow::catch_up`), `None` for every other change.
    pub catch_up: Option<Commit>,
    /// This change follows source landings and never starts early (domain/forge/follows.md, 4).
    pub follows: bool,
    /// A close job produces this change (temper/docs/design/domain/forge/change/README.md, 1).
    pub close: bool,
    /// A write job produces this change. Its initial branch pin is `taken`.
    pub written: bool,
    /// The goal and landing tips, both read by this step.
    pub close_tips: Option<CloseAt>,
    /// The tips read for the last close job that was admitted.
    pub close_at: Option<CloseAt>,
    /// Whether the landing tip contains the catch-up commit (temper/docs/design/domain/forge/change/README.md, 2).
    pub contains_catch_up: Status,
    /// Whether its landing branch's rules ask up to date (domain/forge/change/gates.md, 2).
    pub updates: bool,
    pub mergeable: Status,
    pub gates: Box<[GateReport]>,
    /// The head of the top's outstanding gate delegate, until its terminal result.
    pub live_gate: Option<Commit>,
    pub writer_taken: bool,
    /// Its branch is its requester's held branch (domain/forge/change/README.md, 1).
    pub requester_branch: bool,
    pub drift: Option<Cause>,
    /// The step is reading a state older than the record, counted from its first read.
    pub behind: Option<Wall>,
    /// The observed head is the outstanding update or prepare's write.
    pub update_head: bool,
    pub first: bool,
    pub may_merge: bool,
    pub queue_repair_active: bool,
    /// The task has a pending dependency (jig's `domain/tasks/lifecycle-endings.md`, 1), so it is not ready.
    pub kept: bool,
    /// An open question of the change's current agent stands (domain/forge/change/repairs.md and domain/forge/change/questions.md, 1).
    pub asking: bool,
    /// The end of the window Forgejo is still settling in, when open.
    pub settling: Option<Wall>,
    pub verification: Verification,
    /// The project's `verification_bound` (temper/docs/design/protocol/configuration/engine.md).
    pub verification_bound: Duration,
    /// The step figure's instant for the red wait as it stands or begins this step.
    pub red_until: Option<Wall>,
}

/// Whose failure the head's failed checks establish (change/README.md, 2, step 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fault {
    Change,
    /// Every failed check is the runner's; the most any job was run again at this head.
    Runner {
        reruns: u32,
    },
}

/// Committed delegate and effect results supplied by the top.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectResult {
    /// No effect result is outstanding.
    None,
    /// The requested effect is still outstanding.
    Pending,
    /// The effect was made or found again.
    Made,
    /// A mechanical update conflicted with the base.
    Conflict,
    /// Refused by the client's check before any send: the forge was never asked
    /// (domain/forge/updates.md, 1).
    Stale,
    /// An effect failed permanently.
    Failed,
}

/// Remaining spend and the reserves of the two agent charters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DelegateSpend {
    pub recovery: AuthorityRecovery,
    pub left: u64,
    pub coding: u64,
    pub review: u64,
}

/// Current task and effect standing, independent of the wake trigger.
#[expect(clippy::struct_excessive_bools, reason = "independent task and effect standing")]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Heard {
    /// A counted person's request refused the merge (temper/docs/design/domain/forge/change/gates.md, 1).
    pub review_request: Option<Commit>,
    /// The head its live producing delegate conflicted on, until that delegate ends.
    pub start_conflict: Option<Commit>,
    /// Current authority, translated from jig's live accounting.
    pub lacking: Option<AuthorityHold>,
    pub spend: Option<DelegateSpend>,
    pub delegate: Status,
    /// The repair's successful ending was the flake verdict.
    pub flake: bool,
    /// The repair found no failed test.
    pub no_test: bool,
    /// Its delegate has a claimed or running attempt, or is closing: it finishes
    /// as a run does (temper/docs/design/domain/forge/change/repairs.md).
    pub delegate_running: bool,
    /// Any pushing child (producer, repair, resolution or merge job) is still live,
    /// independent of the current delegate slot (domain/forge/change/repairs.md).
    pub delegate_live: bool,
    /// The requesting closer is waiting on the goal's new work.
    pub closer_waiting: bool,
    pub effect: EffectResult,
    pub released: bool,
    pub cancelled: bool,
}

/// Readback of the queue's branch-write job (temper/docs/design/domain/forge/change/direct.md, 3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DirectLand {
    Landed { commit: Commit, tip: Commit, merged: Option<bool> },
    Conflict,
    Stale,
    Lost,
    Failed,
}

/// The delegate the top should create in the same decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Delegate {
    /// Produce and push the change's branch.
    Produce,
    /// Settle the close request at the landing branch tip.
    Close,
    /// Repair CI or a gate failure on the branch.
    Repair(Repair),
    /// Resolve a conflicting update from a merge in progress.
    Resolve { base: Commit },
    /// Obtain a gate's verdict at the current head.
    Gate { number: u64, head: Commit },
    /// Merge `base` into the head `from`, absent for a catch-up (temper/docs/design/domain/forge/change/repairs.md).
    Merge { base: Commit, from: Option<Commit> },
    /// Combine the current head onto the landing branch at its leased tip.
    Land { tip: Commit, upstream: Option<Commit> },
    /// Check the accepted offer before making the change branch.
    Finish,
    /// Prepare on the change's branch at `before`, at the row's pinned source and base.
    Head { before: Commit },
}

impl Delegate {
    #[must_use]
    pub const fn is_land(&self) -> bool {
        match self {
            Self::Land { .. } => true,
            Self::Produce
            | Self::Close
            | Self::Repair(_)
            | Self::Resolve { .. }
            | Self::Gate { .. }
            | Self::Merge { .. }
            | Self::Finish
            | Self::Head { .. } => false,
        }
    }
}

/// The effect the top should commit after checking authority.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Effect {
    /// Dispatch or retry the follow check at this head.
    FollowCheck { head: Commit },
    /// Run a failed job again without moving the head.
    Rerun { head: Commit },
    /// Open a pull request for the pushed branch.
    Open,
    /// Recreate a deleted held branch at its last known head.
    CreateBranch { head: Commit },
    /// Reopen a pull request closed by another person.
    Reopen,
    /// Restore the change's landing branch after a retarget.
    Retarget,
    /// Merge the landing branch into the change's branch.
    Update { head: Commit, base: Commit },
    /// Rebase the pull request onto `main` (domain/landing-prepare.md, 1.2).
    Prepare { head: Commit, main: Commit },
    /// Merge the pull request at its checked head.
    Merge { head: Commit, base: Commit },
}

/// What the top does with the procedure's one decision.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Decision {
    /// Taking refused its source; the top keeps its failure words (opened.md, 4).
    Failed,
    /// Nothing is due in this snapshot.
    None,
    /// Wait for a fact or deadline to change.
    Wait { until: Option<Wall> },
    /// The landing is short of its `.temper/` owner sign-off.
    WaitForOwner { until: Wall },
    /// Create one bounded delegate.
    Delegate(Delegate),
    /// Commit one effect to the top's outbox.
    Effect(Effect),
    /// Cancel live gate delegates at the head whose CI failed.
    CancelGates { head: Commit },
    /// Cancel the live producing delegate: its early start conflicted (domain/forge/change/questions.md, 1).
    CancelProducer,
    /// Cancel the live CI repair: CI passed at this head and no run is in progress (8.4).
    CancelRepair { head: Commit },
    /// Cancel an idle resolution or landing or CI repair whose pin moved (repairs.md, A resolution's moved head).
    CancelMovedDelegate { head: Commit },
    /// A CI repair ended at this green head. The top records it and steps on (8.4).
    RepairEnded { head: Commit },
    /// The change's CI hold ended; the root releases its task as the deployment's (8.4).
    EndHold,
    /// Tell the top this change is ready for its queue or landing.
    Ready,
    /// Ask the top for the branch's one queue repair.
    QueueRepair,
    /// Finish with the observed merge commit.
    Finish { merge: Commit },
    /// Finish successfully with the producer's no-change explanation.
    NoChange,
    /// Finish cancellation after the top settles pending effects.
    Cancel,
    /// Hold the task and tell its requester why.
    Hold(Cause),
    /// The same judgement still holds; no fresh measurement was taken.
    ReplayJudgement(Replay),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Replay {
    RedStands { head: Commit },
    Rejected { head: Commit },
    CloseRefused { branch: Commit, landing: Commit },
}

impl Replay {
    #[must_use]
    pub const fn cause(self) -> Cause {
        match self {
            Self::RedStands { .. } => Cause::RedStands,
            Self::Rejected { .. } => Cause::Rejected,
            Self::CloseRefused { .. } => Cause::CloseRefused,
        }
    }
}

/// A next state and its decision from one coherent snapshot.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Stepped {
    pub change: Change,
    pub decision: Decision,
    pub took: Option<Took>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Took {
    Taken(u32),
    Dropped(u32),
}

/// Bounds on delegates, updates, stalls and supplied gate facts
/// (temper/docs/design/domain/agent/tools-change.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Limits {
    /// Re-runs of a job the runner failed at one head, counted by the forge's attempts.
    pub reruns: u32,
    pub repairs: u32,
    pub resolutions: u32,
    pub updates: u32,
    /// Questions a change takes from its making or its last release (domain/forge/change/questions.md, 1).
    pub questions: u32,
    /// Tasks a change's delegate may make beside its foremen.
    pub tasks: u32,
    pub stall: Duration,
    /// Unknown CI execution time exempt from the stall (domain/forge/change/stalls.md, 2).
    pub unknown_grace: Duration,
    /// Wait for a runner at checking (domain/forge/change/stalls.md, 2).
    pub runner_wait: Duration,
    pub gates: u32,
    pub clean_heads: u32,
}

/// How a change takes its agents' questions (domain/forge/change/questions.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Route {
    #[default]
    None,
    Up,
}

/// Open questions a change's record keeps at most (domain/forge/change/questions.md, 1).
pub const QUESTIONS_OPEN: usize = 128;
/// Bytes of a question's first line kept on the record and shown on the panel.
pub const QUESTION_LINE: usize = 256;

/// A change's relay of its agents' questions (domain/forge/change/questions.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Questions {
    pub route: Route,
    /// Questions taken since the change was made or last released.
    pub taken: u32,
    /// Open questions in the order taken; the first is the one being worked.
    pub open: Box<[Open]>,
    pub waiting: Box<[Waiting]>,
    /// The newest answers, kept oldest first for later work.
    pub answered: Box<[Answered]>,
    /// The newest amendments, kept oldest first under either question route.
    pub amended: Box<[Amended]>,
    /// Replies that did not fit the step's message room, oldest first.
    pub replies: Box<[Reply]>,
}

/// Feedback owed to the sender of a message (domain/forge/change/notices.md, 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Reply {
    pub target: u64,
    /// A fallback for a question answers it; other feedback is words.
    pub question: Option<u64>,
    pub words: Box<[u8]>,
}

/// Answers kept for later work at most.
pub const ANSWERS_KEPT: usize = 16;
/// Amendments kept for later work at most.
pub const AMENDMENTS_KEPT: usize = 16;

/// An amendment kept for later work (domain/forge/change/questions.md, 1,
/// Its amendments, kept for later work).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Amended {
    pub revision: u64,
    pub reason: Box<[u8]>,
}

/// A ruling kept for later work (temper/docs/design/domain/forge/change/questions.md, 1,
/// Its answers, kept for later work).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Answered {
    pub revision: u64,
    pub asker: u64,
    pub number: u64,
    pub line: Box<[u8]>,
    pub answer: Box<[u8]>,
}

/// Words retained until the requester is told (domain/forge/change/questions.md, 1).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Waiting {
    pub from: u64,
    pub number: u64,
    pub words: Box<[u8]>,
    pub passed: Option<u64>,
}

/// Words a change's record keeps at most.
pub const WORDS_WAITING: usize = 16;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Open {
    /// The asking task: the change's producing task, a repair or a resolution.
    pub asker: u64,
    /// The question's number in the change's inbox, which its answer names.
    pub number: u64,
    /// Its words' first line, at most `QUESTION_LINE` bytes, cut on a UTF-8 boundary, marked "…".
    pub line: Box<[u8]>,
    /// The question's whole words, within the deployment's message bound.
    pub words: Box<[u8]>,
    pub stands: Stands,
    /// The person task carrying this question, if it was not passed up in question form.
    pub person: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stands {
    /// Waiting its turn to be passed up.
    Taken,
    /// Asked of the change's requester, the change kept by its own question.
    Asked,
    /// Answered by the requester, but not yet relayed to the asker.
    Held { answer: Box<[u8]>, question: u64, blocked: Option<Blocked> },
}

/// The current blocker of a held answer (temper/docs/design/domain/forge/change/notices.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Blocked {
    /// None means the step has insufficient message room.
    pub dependency: Option<u64>,
    pub since: Wall,
}

/// One change ready for a landing branch's derived queue.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Ready {
    pub task: u64,
    pub priority: i32,
    pub since: Wall,
}

impl State {
    /// The commit named by this step, if it pins one.
    #[must_use]
    pub fn pinned_head(&self) -> Option<Commit> {
        match self {
            Self::Checking { head }
            | Self::Gating { head, .. }
            | Self::Queued { head, .. }
            | Self::First { head, .. }
            | Self::Ready { head, .. }
            | Self::Judging { head, .. }
            | Self::CancellingGates { head }
            | Self::Recreating { head }
            | Self::WaitingCopy { head, .. }
            | Self::Landing { head } => Some(*head),
            Self::Updating { from, .. } | Self::Preparing { from, .. } => Some(*from),
            Self::Taking { .. }
            | Self::Producing { .. }
            | Self::Opening { .. }
            | Self::Reopening { .. }
            | Self::WaitingProducer { .. }
            | Self::Resolving { .. }
            | Self::Repairing { .. }
            | Self::Landed { .. }
            | Self::Red { .. }
            | Self::Cleared { .. }
            | Self::Uncleared { .. }
            | Self::NoChange { .. }
            | Self::Held { .. }
            | Self::Ended => None,
        }
    }

    /// The change's procedure step, in accounts (domain/forge/waits.md, 9).
    #[must_use]
    pub fn step_name(&self) -> &'static [u8] {
        match self {
            Self::Taking { .. } => b"taking",
            Self::Producing { .. } => b"producing",
            Self::Opening { .. } => b"opening",
            Self::Recreating { .. } => b"recreating",
            Self::Reopening { .. } => b"reopening",
            Self::Checking { .. } => b"checking",
            Self::Gating { .. } => b"gating",
            Self::Judging { .. } => b"judging",
            Self::CancellingGates { .. } => b"cancelling gates",
            Self::Ready { .. } => b"ready",
            Self::Queued { .. } => b"queued",
            Self::First { .. } => b"first",
            Self::Updating { .. } => b"updating",
            Self::Preparing { .. } => b"preparing",
            Self::WaitingProducer { .. } => b"waiting producer",
            Self::Resolving { .. } => b"resolving",
            Self::Repairing { .. } => b"repairing",
            Self::WaitingCopy { .. } => b"waiting for copy repair",
            Self::Landing { .. } => b"landing",
            Self::Landed { .. } => b"landed",
            Self::Red { .. } => b"red",
            Self::Cleared { .. } => b"cleared",
            Self::Uncleared { .. } => b"uncleared",
            Self::NoChange { .. } => b"no change",
            Self::Ended => b"ended",
            Self::Held { was, .. } => was.step_name(),
        }
    }
}
