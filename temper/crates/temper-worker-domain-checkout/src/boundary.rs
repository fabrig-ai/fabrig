//! The records that cross the boundary with the checkout's parent, the
//! worker's root domain (4.5), which routes them to and from the
//! checkout's clients and the protocol layer. The checkout defines them; its
//! parent depends on it.
//!
//! A client's hold on a workspace: an [`Event::Prepare`]
//! is answered by exactly one [`Request::Prepared`], after a
//! [`Request::Held`] that names the hold if it was admitted; the client
//! addresses the hold by that name until an [`Event::Release`], answered by
//! exactly one [`Request::Released`], and may meanwhile push or save, each
//! answered by exactly one [`Request::Pushed`] or [`Request::Saved`]. Every
//! record back carries the client's token (4.2). An update to a base starts
//! with [`Event::Warm`], answered by [`Request::Warmed`] after `Held` if
//! admitted. Only a ready update proceeds to [`Event::Place`], answered by
//! [`Request::Placed`]; the client never releases the hold.
//!
//! Operations go out with
//! exactly one terminal event in: an [`Request::Io`] is ended by exactly one
//! [`Event::Done`], after a [`Request::Cancel`] too, and its `owner`, the
//! hold's token, is echoed on it.
//!
//! A step ends at most one of a client's prepares, pushes and saves (one
//! `Prepared`, `Pushed` or `Saved`), beside the `Held` of a prepare it
//! admits or the `Released` of a hold released as that ended.
//!
//! A hold runs one operation at a time: a prepare, a push or a save. A push
//! or a save asked for while another is under way, or of a hold whose
//! prepare did not succeed, is refused. A request that names a hold that has
//! been released is dropped: the name travelled down while the `Released`
//! travelled up (5.2).

use alloc::boxed::Box;

use skein_lib::{Duration, Time, Token};

use crate::bases::{Placed, WarmHook, WarmSpec, Warmed};
use crate::git::{Commit, Done, Missing, Op, Place, Trees};

/// Hook exchange during checkout preparation (temper/docs/design/protocol/tooling.md, 4.1 and 4.3).
#[derive(PartialEq, Eq, Debug)]
pub enum PreMerge {
    Check {
        at: Place,
        kind: HookKind,
        conflicted: bool,
    },
    Run {
        at: Place,
        kind: HookKind,
        head: Commit,
        base: Commit,
        seconds: Option<u32>,
        budget: Option<HookBudget>,
        member: Option<u32>,
    },
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HookKind {
    PreMerge,
    Merge,
}

impl HookKind {
    #[must_use]
    pub const fn verb(self) -> &'static [u8] {
        match self {
            Self::PreMerge => b"pre-merge",
            Self::Merge => b"merge",
        }
    }

    #[must_use]
    pub const fn path(self) -> &'static [u8] {
        match self {
            Self::PreMerge => b".temper/hooks/pre-merge",
            Self::Merge => b".temper/hooks/merge",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HookBudget {
    pub deadline: Time,
    pub margin: Duration,
}

impl HookBudget {
    #[must_use]
    pub fn allows(self, now: Time, time: Duration) -> bool {
        self.deadline.saturating_since(now) >= self.margin.saturating_add(time)
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum PreMergeAnswer {
    Absent,
    Found { seconds: Option<u32> },
    Refused { note: PreMergeNote },
    Ran { trees: Option<Trees>, note: PreMergeNote },
    MergeRan { left: Option<Left>, note: PreMergeNote },
    Deadline,
}

#[derive(PartialEq, Eq, Debug)]
pub enum PreMergeNote {
    Said { text: Box<[u8]>, stderr: Box<[u8]> },
    TreesDidNotMerge { stderr: Box<[u8]> },
}

/// parent -> checkout
#[derive(PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Event {
    /// Release a cut run, marking its workspace if its last save succeeded.
    Keep { hold: Token },
    /// The answer to this hold's landed-dependency question; dropped unless waiting.
    DependencyLanded { hold: Token, landed: bool },
    /// A push waits for an answer before it touches the remote.
    PushAdmission { hold: Token, answer: Result<Admitted, Box<[u8]>> },
    /// The engine settled this hold's documents push, or explicitly refused its outcome.
    DocumentsTold { hold: Token, answer: Result<(), Box<[u8]>> },
    /// A piece exchange or the received tell settled.
    FilesAnswered { hold: Token, answer: crate::files::Answer },
    /// Hand files after step 7 saves (if any), before releasing the workspace.
    HandFiles { hold: Token },
    /// A clear supersedes check writes still in flight.
    Reds { hold: Token, action: crate::git::Reds },
    /// Prepare a workspace for `spec`, on behalf of `client`, which holds it
    /// until it releases it. Answered by exactly one `Prepared`, after a
    /// `Held` if it was admitted.
    Prepare { client: Token, spec: Spec },
    /// Update a repository's base on behalf of `client`.
    Warm { client: Token, spec: WarmSpec },
    /// Settle the update after its hook ended.
    Place { hold: Token, hook: WarmHook },
    /// A kind-3 job, which may transform the trees of its one merge.
    PrepareMergeJob { client: Token, spec: Spec },
    /// The terminal for a pre-merge probe or run, even after `Stop`.
    PreMerge { hold: Token, answer: PreMergeAnswer },
    /// Commit what each writable repository of the workspace `hold` holds,
    /// exactly as it is, and push it to the repository's push branch.
    /// Answered by exactly one `Pushed`.
    Push {
        hold: Token,
        message: Message,
        /// The exit named by the checked delivery, if any.
        way: Option<Box<[u8]>>,
    },
    /// Deliver a job without claiming findings. Answered by exactly one `Pushed`.
    PushJob { hold: Token, message: Message },
    /// Keep work in progress unchecked on each push branch; answered by `Pushed`.
    /// A step in flight settles, but no new step starts at or after `deadline`.
    PushUnchecked { hold: Token, deadline: Time },
    /// The same, to the saved-work destination of each writable
    /// repository. Answered by exactly one `Saved`.
    Save { hold: Token, message: Message },
    /// End the prepare, push or save under way for `hold` once the operation
    /// in flight has settled, without starting another: its answer says it
    /// was aborted, and nothing touches the workspace afterwards. A prepare's
    /// operation is cancelled; a push's or a save's is not, but runs to its
    /// end, which its deadline bounds, so that a push that lands is reported
    /// landed. With nothing under way, nothing happens.
    Abort { hold: Token },
    /// The attempt's stop bound passed: cancel even a push or save in flight,
    /// never verify it or start another operation on this hold. Its terminal
    /// still comes; a push known to have landed is reported landed.
    Cut { hold: Token },
    /// Give the workspace of `hold` back to the cache, aborting what is under
    /// way first, as `Abort` does. Answered by exactly one `Released`, once
    /// nothing touches the workspace.
    Release { hold: Token },
    /// Terminal for `Io`.
    Done { owner: Token, done: Done },
}

/// checkout -> parent
#[derive(PartialEq, Eq, Debug)]
pub enum Request {
    /// Ask whether a starting head's dependency has landed.
    DependencyLanded {
        client: Token,
        head: Commit,
    },
    /// Read the current exits before publishing any part of a checked copy delivery.
    CheckOfferWay {
        client: Token,
        hold: Token,
        repository: u32,
        branch: Box<[u8]>,
        way: Option<Box<[u8]>>,
    },
    AdmitPush {
        client: Token,
        hold: Token,
        repository: u32,
        branch: Box<[u8]>,
        expected: Option<Commit>,
        commit: Commit,
        admission: Admission,
    },
    /// Tell the engine a finished documents push or delivery no-op.
    TellDocuments {
        client: Token,
        hold: Token,
        outcome: Box<Landing>,
        phase: DocumentsSavePhase,
    },
    AskFiles {
        client: Token,
        hold: Token,
        ask: crate::files::Ask,
    },
    FilesHanded {
        client: Token,
        report: crate::files::Report,
    },
    WithdrawAdmission {
        client: Token,
    },
    /// A check results file, from the repository at its spec index.
    Results {
        client: Token,
        check: u64,
        repository: u32,
        bytes: Option<Box<[u8]>>,
    },
    /// Every writable repository has been read for this check.
    ResultsEnd {
        client: Token,
        check: u64,
    },
    /// The prepare or base update for `client` was admitted, and `hold` names it from now on.
    Held {
        client: Token,
        hold: Token,
    },
    /// The prepare for `client` has ended: exactly one per `Prepare`.
    Prepared {
        client: Token,
        prepared: Prepared,
    },
    /// Exactly one per `Warm`; only `Ready` needs a `Place`.
    Warmed {
        client: Token,
        warmed: Warmed,
    },
    /// Exactly one per `Place`, ending the update.
    Placed {
        client: Token,
        placed: Placed,
    },
    /// The push for `client` has ended: exactly one per `Push`.
    Pushed {
        client: Token,
        outcome: Outcome,
    },
    /// The save for `client` has ended: exactly one per `Save`.
    Saved {
        client: Token,
        outcome: Outcome,
    },
    /// The workspace `client` held is back in the cache: exactly one per
    /// `Release`, once nothing touches the workspace.
    Released {
        client: Token,
    },
    /// Find or run the merge job's hook in the checked-out head.
    PreMerge {
        client: Token,
        hold: Token,
        op: PreMerge,
    },
    /// What the hook gave (or why its trees were not used).
    PreMergeNote {
        client: Token,
        note: PreMergeNote,
    },
    /// A repository's copy from its base failed or never ran, and the repository is made from
    /// nothing instead: the worker's log line, `detail` in the form of a failed prepare's with
    /// the stage `copy` (domain/worker/checkouts-prepare.md, 1.1 and 12.1).
    CopyFailed {
        client: Token,
        detail: Box<[u8]>,
    },
    /// Ask io for `op`, giving up at `deadline`: io runs the race (5.3).
    Io {
        owner: Token,
        op: Op,
        deadline: Time,
    },
    /// Abandon the `Io` in flight for `owner`. Its terminal event still comes:
    /// `Done` with `Cancelled`, or whichever outcome won the race.
    Cancel {
        owner: Token,
    },
}

/// What a workspace is prepared for.
#[derive(PartialEq, Eq, Debug)]
pub struct Spec {
    /// The workstream: the work on one item, whose runs share a workspace, so
    /// that a later one finds the repositories already cloned. Compared byte
    /// for byte, never interpreted.
    pub key: Box<[u8]>,
    /// The project's rerun bound, if it states one.
    pub rerun: Option<u32>,
    /// The repositories, side by side, each named once.
    pub repositories: Box<[Repository]>,
    pub documents: Option<Box<crate::documents::Item>>,
    pub files: Option<Box<crate::files::FilesItem>>,
    /// Whether the repositories may be copied from their remotes' bases
    /// (domain/worker/checkouts-prepare.md, 1.1): a run's prepare and a close
    /// job's say so, every other job's does not.
    pub bases: bool,
}

/// A repository of a spec.
#[derive(PartialEq, Eq, Debug)]
pub struct Repository {
    /// This task's saved-work branch, under this repository's prefix.
    pub save: Option<Box<[u8]>>,
    /// Every push must wait for the engine to admit it.
    pub admit: bool,
    pub copy: bool,
    pub offer: Option<OfferTarget>,
    /// Its directory in the workspace, beside the others': one path
    /// component, so neither empty, `.` nor `..`, without `/` or NUL, and not
    /// `.git` in any case.
    pub name: Box<[u8]>,
    /// The forge's address for it, which the protocol layer maps to a URL:
    /// never interpreted.
    pub remote: Box<[u8]>,
    /// The program its item names, carried to io, never read.
    pub git: Option<Box<[u8]>>,
    pub start: Start,
    /// Who the worker is to the forge for this repository, and who commits to
    /// it: a name the protocol layer maps to credentials and an author.
    pub identity: u32,
    /// The forge account whose entry of the identity's value authenticates git
    /// on this repository (protocol/channel.md, section 4); copied, never read.
    pub account: Option<u64>,
    /// The branch a change is pushed to, if the repository may be written.
    pub push: Option<Box<[u8]>>,
    /// Prepare-only branches, in member order, each created and never moved.
    pub prefixes: Box<[Box<[u8]>]>,
    /// Exact old head required for the push branch; None requests
    /// ordinary fast-forward. Successful pushes advance this condition.
    pub expected: Option<Commit>,
    /// Head of this task's last checked push to `push`, as the engine recorded it.
    /// Evidence only when prepare fetched that push head and the checkout starts on it
    /// (temper/docs/design/domain/worker/checkouts.md, A task's own delivery outlives its hold).
    pub delivered: Option<Commit>,
    /// Landing branch comparison, used by producer merge starts and Branch starts on the push target.
    pub landing: Option<Box<[u8]>>,
    /// Named commit pinned for this hold's checks (temper/docs/design/domain/worker/checkouts.md, A named pin).
    pub pin: Option<Commit>,
}

/// The checked offer destination, separate from the copy itself.
#[derive(PartialEq, Eq, Debug)]
pub struct OfferTarget {
    pub branch: Box<[u8]>,
    pub expected: Option<Commit>,
}

/// The extra facts attached to an admitted push.
#[derive(PartialEq, Eq, Debug)]
pub enum Admission {
    Ordinary,
    Checked {
        claims: AdmitClaims,
        merge_base: Commit,
        finish_hook: bool,
    },
    Publication {
        base: Commit,
    },
    Offer {
        message: Message,
        finish: FinishHook,
        way: Option<Box<[u8]>>,
        hook: Option<Box<[u8]>>,
        goals: crate::goals::Delivery,
    },
    Rewind,
    Documents {
        change: crate::documents::Change,
        parent: Option<Commit>,
    },
}

/// The distinct claim and revert lines from a checked change's own commits.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct AdmitClaims {
    pub lines: Box<[ClaimLine]>,
    pub reverts: Box<[[u8; 32]]>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ClaimLine {
    pub finding: u32,
    pub test: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FinishHook {
    Same,
    Other,
    None,
}

/// Where a repository starts. Whatever the workspace held, nothing local is
/// authoritative: it is fetched and checked out afresh.
#[derive(PartialEq, Eq, Debug)]
pub enum Start {
    /// The tip of a base branch. If the forge does not have it, it is created
    /// there from the default branch, only created, never moved, for a
    /// repository that may be written; for one that may not, it is missing.
    Base {
        branch: Box<[u8]>,
    },
    /// The tip of a branch, which must exist.
    Branch {
        branch: Box<[u8]>,
    },
    /// A commit, which must exist.
    Commit {
        commit: Commit,
    },
    Replay {
        branch: Box<[u8]>,
        from: Commit,
        onto: Commit,
    },
    /// Saved work: the tip of the saved-work branch, which must exist.
    Saved {
        branch: Box<[u8]>,
    },
    /// Fetch the branch and base, check out the branch and leave their merge
    /// in progress. The next commit records both parents even if unchanged.
    Merge {
        branch: Box<[u8]>,
        base: Commit,
    },
    /// A landing's ordered members, combined during preparation (temper/docs/design/domain/worker/jobs.md).
    Prepare {
        request: Box<CandidateSpec>,
    },
    /// The tip of a base branch with each head merged into it in order, each
    /// merge committed (domain/worker/checkouts.md).
    Merged {
        branch: Box<[u8]>,
        heads: Box<[Commit]>,
    },
    /// Prepare a projected head for this same writable branch, without a merge.
    Head {
        branch: Box<[u8]>,
        request: Box<HeadSpec>,
    },
    /// The land job borrows a clone and reads its destination itself, within its attempt clock.
    Land,
    /// Lay method files over a pinned commit, then create just this branch after admission.
    PublishWays {
        base: Commit,
        branch: Box<[u8]>,
        request: Box<crate::write::Request>,
    },
    /// Lay method files over the leased tip without checking out the tree.
    Write {
        branch: Box<[u8]>,
        request: Box<crate::write::Request>,
    },
}

/// A prepared landing's inputs (temper/docs/design/domain/worker/jobs.md, 2).
#[derive(PartialEq, Eq, Debug)]
pub struct HeadSpec {
    pub source: Commit,
    pub base: Commit,
    pub title: Box<[u8]>,
}

/// A round's merge train inputs (temper/docs/design/domain/worker/jobs.md). Boxed only
/// for prepares, so other checkout starts do not carry its messages.
#[derive(PartialEq, Eq, Debug)]
pub struct CandidateSpec {
    pub base: Commit,
    pub from: Commit,
    pub upstream: Option<Commit>,
    pub hooks: Option<CandidateHooks>,
    pub members: Box<[CandidateMember]>,
}

/// The prepare attempt's clock, captured before workspace preparation starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CandidateHooks {
    pub deadline: Time,
    pub ceiling: u32,
}

/// One member's head, combination and complete commit messages, in the round's order.
#[derive(PartialEq, Eq, Debug)]
pub struct CandidateMember {
    pub number: u64,
    pub head: Commit,
    pub message: Box<[u8]>,
    pub squash_message: Box<[u8]>,
    pub squash: bool,
    pub head_trailers: bool,
}

/// The title shared by a drain's save and a crashed workspace's take-up.
pub const SAVED: &[u8] = b"Save unfinished work";

/// A commit's message.
#[derive(PartialEq, Eq, Debug)]
pub struct Message {
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
}

/// How a prepare ended.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Prepared {
    /// The workspace is ready, in the directory io names `workspace`: each
    /// repository at its starting point.
    Ready { workspace: Token, conflicts: Box<[Conflicts]>, replayed: Box<[Conflicts]> },
    /// A crashed hold was saved before preparing this workspace as a saved start.
    Recovered {
        workspace: Token,
        conflicts: Box<[Conflicts]>,
        saved: Box<[crate::git::KeptRepository]>,
        replayed: Box<[Conflicts]>,
    },
    /// The members' prefixes and conflicts, prepared without a process.
    Candidate { workspace: Token, outcome: Candidate },
    /// Refused at the entrance: nothing is held.
    Refused { refusal: Refusal },
    /// It failed: the hold stays, for the client to release.
    Failed { failure: Failure, detail: Box<[u8]> },
    /// It was aborted: the hold stays, for the client to release.
    Aborted,
}

/// Originally conflicted paths in one repository, named by its spec index.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Conflicts {
    pub repository: u32,
    pub files: Box<[Box<[u8]>]>,
    /// There are more conflicted paths than the retained prefix.
    pub cut: bool,
}

/// Why a prepare failed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Failure {
    /// The forge could not be reached, something failed on the worker's
    /// side, or an operation ran out of time: trying again may succeed.
    Transient,
    /// The forge does not have what the spec names for the repository at
    /// `repository`, its place in the spec: the repository, a branch (the
    /// default branch, for a base branch to be created from) or a commit.
    Missing { repository: u32, missing: Missing },
    /// The forge refused the identity of the repository at `repository`.
    Refused { repository: u32 },
    /// The head that did not merge cleanly into the base.
    Conflicted { repository: u32, head: Commit },
}

/// Why a request was refused at the entrance.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Refusal {
    /// A prepare: the workstream's workspace is held. A push or a save: the
    /// hold is not ready, as an operation is under way or its prepare did not
    /// succeed.
    Busy,
    /// A prepare: every workspace is held, and the cache has no room for
    /// another.
    Full,
    /// It does not fit the limits.
    Invalid,
}

/// How a push or a save ended.
#[derive(PartialEq, Eq, Debug)]
pub enum Outcome {
    /// What came of each repository, in the spec's order. Pushing several is
    /// not atomic: each lands or not on its own.
    Pushed { landings: Box<[Landing]>, documents: Option<Box<crate::documents::Saved>> },
    /// Refused at the entrance: nothing was committed or pushed.
    Refused { refusal: Refusal },
}

/// The engine's answer to a push admission.
#[derive(PartialEq, Eq, Debug)]
pub enum Admitted {
    Push,
    Publication,
    Offer(Offer),
    /// The checked offer matches one that stands; no push is needed.
    StandingOffer(Offer),
}

/// The number and resolved exit the engine names at admission.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Offer {
    pub number: u32,
    pub way: Option<Box<[u8]>>,
}

/// What came of one repository in a push or a save. A push that failed in a
/// way that may have landed (it ran out of time, broke, or lost the forge on
/// the way) is checked by fetching its branch: it landed if the branch is at
/// its commit.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Landing {
    /// The dependency's landing tip was merged locally; check and deliver again.
    CaughtUp { tip: Commit },
    /// Unchecked work was saved after merging the dependency's landing tip.
    CaughtUpSaved { commit: Commit, tip: Commit },
    /// The dependency's landing tip left a merge in progress.
    CaughtUpConflict { files: Box<[Box<[u8]>]> },
    /// The design delivery merged this fetched goal tip before pushing.
    DesignMerged { commit: Commit, tip: Commit },
    /// The goal tip left a merge in progress for the run to settle.
    DesignConflict { files: Box<[Box<[u8]>]> },
    /// The first path refused by the Markdown-only or goal-plan rules.
    DesignCode { path: Box<[u8]>, goal_plan: Option<crate::goal_plan::Why> },
    /// Three leased attempts found the goal branch moving.
    DesignMoving,
    /// Unchecked pushes to the goal branch are not deliveries.
    DesignUnchecked,
    /// Originally conflicted paths still contain a merge marker. No commit
    /// or push was made for this repository.
    Conflicted { files: Box<[Box<[u8]>]> },
    /// A failed commit or push, with bounded diagnostics supplied by io.
    Explained { fault: crate::git::Fault, diagnostic: crate::git::PushDiagnostic },
    /// `commit` is on the branch now.
    Landed { commit: Commit },
    /// A checked copy is pinned at `commit`, with a new offer at that commit.
    Offered { commit: Commit, offer: Offer, copy_moved: bool },
    /// The engine found a standing offer for this commit and documents.
    OfferStanding { commit: Commit, offer: Offer },
    /// Every combined prefix was created; this is the last, with its branch.
    Prefixes { commit: Commit, branch: Box<[u8]> },
    /// The branch is somewhere the commit does not descend from, so the push
    /// was rejected. For a push: the branch moved since the workspace started
    /// from it, or since the last push landed there. For a save: the
    /// saved-work branch moved since the workspace started from it; a save
    /// from any other start to a saved-work branch that exists is always
    /// moved.
    Moved,
    /// The forge could not be reached, something failed on the worker's
    /// side, or it ran out of time, and it did not land: trying again may
    /// succeed.
    Failed,
    /// The engine did not admit the push.
    Unadmitted { words: Box<[u8]> },
    /// The forge refused the push.
    Refused,
    /// Nothing to push: the tree is as the repository started (or, for a
    /// push, as the last push left it). Every read-only repository's.
    Unchanged,
    /// Not pushed: an abort or a release came first. A push or a save in
    /// flight is never cancelled: the repository it is pushing when they come
    /// has its own landing, and those after it are aborted.
    Aborted,
}

impl Start {
    pub(crate) const fn is_saved(&self) -> bool {
        match self {
            Self::Saved { .. } => true,
            Self::Base { .. }
            | Self::Branch { .. }
            | Self::Commit { .. }
            | Self::Replay { .. }
            | Self::Merge { .. }
            | Self::Prepare { .. }
            | Self::Head { .. }
            | Self::Write { .. }
            | Self::PublishWays { .. }
            | Self::Land
            | Self::Merged { .. } => false,
        }
    }
}

/// The ordered outcomes of a round (temper/docs/design/domain/worker/jobs.md).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Candidate {
    pub members: Box<[Combination]>,
}

/// Each member is combined onto the prefix below or skipped, with its conflict told apart.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Combination {
    Combined { member: u64, commit: Commit, squash: bool, settled: Option<MemberConflict> },
    Conflict { member: u64, conflict: MemberConflict, left: Option<Left> },
}

/// At a delivery or as the run ends (temper/docs/design/domain/documents/README.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentsSavePhase {
    Delivery,
    RunEnd,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MemberConflict {
    pub branch: bool,
    pub count: u64,
    pub files: Box<[Box<[u8]>]>,
    pub cut: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Left {
    Left,
    None,
    Failed,
    Time,
    Deadline,
}

/// A pre-merge or merge hook without a repository time (hooks.md, 2.3).
pub const DEFAULT_HOOK_SECONDS: u32 = 600;
