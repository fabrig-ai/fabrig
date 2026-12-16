//! temper's application parts (jig's `protocol/channel/owners.md`, 1.2): what the
//! engine gives a run's workspace, beside jig's assignment, and what a run
//! left on the forge, beside jig's answer. In the domain they travel typed
//! beside jig's records; on the channel they are temper's bytes.

pub use crate::push::{PushDiagnostic, PushFailure, PushReason};
use alloc::boxed::Box;
pub use temper_worker_domain_checkout::{DocumentsSavePhase, goals};

/// Workspace items whose channel bytes did not decode (protocol/channel.md, 7).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Undecodable;

/// A run's application read or report (temper/docs/design/domain/forge/reds.md, 5.4 and 5.6).
/// A check's report (temper/docs/design/domain/forge/reds.md, 5.6).
#[derive(Hash, PartialEq, Eq, Debug)]
pub struct CheckResults {
    pub tag: u64,
    pub check: u64,
    pub tree: Box<[u8]>,
    pub base: Option<Box<[u8]>>,
    pub verdict: Verdict,
    pub passed: Box<[Box<[u8]>]>,
    pub failed: Box<[Box<[u8]>]>,
    pub flakes: Box<[Flake]>,
}

#[derive(Hash, PartialEq, Eq, Debug)]
pub struct Flake {
    pub key: Box<[u8]>,
    pub log: Box<[u8]>,
}

#[derive(Hash, PartialEq, Eq, Debug)]
pub enum Verdict {
    Passed,
    Refused,
}

#[derive(PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "the documents outcome keeps its bounded diagnostics inline")]
pub enum Ask {
    Reds,
    Results(CheckResults),
    CheckOfferWay {
        tag: u64,
        branch: Box<[u8]>,
        way: Option<Box<[u8]>>,
    },
    AdmitPublication {
        tag: u64,
        branch: Box<[u8]>,
        base: [u8; 32],
        commit: [u8; 32],
    },
    Admit {
        tag: u64,
        branch: Box<[u8]>,
        expected: Option<[u8; 32]>,
        commit: [u8; 32],
        offer: Option<OfferFacts>,
        rewind: bool,
        documents: Option<DocumentsChange>,
        documents_parent: Option<[u8; 32]>,
        claims: Option<AdmitClaims>,
        merge_base: Option<[u8; 32]>,
        finish_hook: bool,
    },
    /// A started dependency's landing (temper/docs/design/domain/worker/checkouts.md, Its ask).
    Landed {
        head: [u8; 32],
    },
    Documents(DocumentsEnd),
    WaitingPiece {
        number: u64,
        offset: u32,
    },
    Received {
        numbers: Box<[u64]>,
    },
    Hand {
        name: Box<[u8]>,
        size: u32,
        sha256: [u8; 32],
        offset: u32,
        bytes: Box<[u8]>,
    },
}

pub use temper_worker_domain_checkout::{AdmitClaims, ClaimLine};

#[derive(PartialEq, Eq, Debug)]
pub struct DocumentsEnd {
    pub landing: Landing,
    pub phase: Option<DocumentsSavePhase>,
}

#[derive(PartialEq, Eq, Debug)]
pub struct OfferFacts {
    pub wake: bool,
    pub goals: goals::Delivery,
    pub title: Box<[u8]>,
    pub body: Box<[u8]>,
    pub finish: FinishHook,
    /// The exit named by the agent, if any.
    pub way: Option<Box<[u8]>>,
    /// The checked tree's deliver object id, in lowercase hexadecimal.
    pub hook: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FinishHook {
    Same,
    Other,
    None,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Answer {
    Kept,
    Landed,
    Unlanded,
    Admitted,
    PublicationAdmitted,
    Unadmitted { words: Box<[u8]> },
    Offered { number: u32, way: Option<Box<[u8]>>, standing: bool },
    Reds { reds: Box<[Red]>, watch: Box<[Box<[u8]>]> },
    Piece { bytes: Box<[u8]> },
    Handed { number: u64 },
    NotWaiting,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Red {
    pub key: Box<[u8]>,
    pub head: Box<[u8]>,
}

/// An assignment's items do not decode (temper/docs/design/protocol/wires.md, 5).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ItemsRefusal {
    Invalid,
    Version(jig_domain_host::Mismatch),
}

/// A job's command, request bytes and close asks, decoded by the service
/// (temper/docs/design/domain/worker/jobs.md).
#[derive(PartialEq, Eq, Debug)]
pub struct JobSpec {
    pub command: Box<[u8]>,
    pub request: Box<[u8]>,
    pub refusal: bool,
    /// The engine’s limit on a typed refusal result.
    pub result: u32,
    pub outdated: bool,
    /// Decoded only for kind 5.
    pub finish: Option<FinishRequest>,
    /// Decoded only for kind 7; replaces the opaque request bytes there.
    pub write: Option<Box<crate::checkout::write::Request>>,
    /// Decoded only for kind 9; replaces the opaque request bytes there.
    pub trial: Option<Box<TrialRequest>>,
    /// Decoded only for kind 10; replaces the opaque request bytes there.
    pub land: Option<Box<LandRequest>>,
    /// Decoded only for kind 11; replaces the opaque request bytes there.
    pub warm: Option<Box<WarmRequest>>,
}

/// The immutable warm request (temper/docs/design/domain/worker/jobs.md, 2, kind 11).
#[derive(PartialEq, Eq, Debug)]
pub struct WarmRequest {
    pub repository: Box<[u8]>,
    pub branch: Box<[u8]>,
    pub head: [u8; 32],
}

/// The answer encoded by the service at the worker wire.
#[derive(PartialEq, Eq, Debug)]
pub enum WarmEnd {
    Warmed { head: [u8; 32] },
    NoHook,
}

/// The finish job asks for a check, a push, or both (temper/docs/design/domain/worker/jobs.md, 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FinishRequest {
    pub hook: bool,
    pub push: bool,
}

/// The trial job's finding and claim, exact hook arguments, and remaining count.
#[derive(PartialEq, Eq, Debug)]
pub struct TrialRequest {
    pub project: u32,
    pub number: u32,
    pub claim: u32,
    pub source: Box<[u8]>,
    pub ids: Box<[Box<[u8]>]>,
    pub trials: u32,
}

/// The trials completed in this assignment, including CPU spent on the last trial.
#[derive(PartialEq, Eq, Debug)]
pub struct TrialResult {
    pub passed: u32,
    pub cpu_ms: u64,
    pub end: TrialEnd,
}

#[derive(PartialEq, Eq, Debug)]
pub enum TrialEnd {
    Done,
    Failed { trial: u32, log: Box<[u8]> },
    Unrun { words: Box<[u8]> },
    Time,
}

/// The publish ways job's typed receipt, encoded by the worker service.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Publication {
    Pushed { commit: [u8; 32] },
    Exists,
}

/// The immutable land job request (temper/docs/design/domain/worker/jobs.md, kind 10).
#[derive(PartialEq, Eq, Debug)]
pub struct LandRequest {
    pub branch: Box<[u8]>,
    pub tip: crate::checkout::git::Commit,
    pub land: Land,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Land {
    Member { member: crate::checkout::CandidateMember, upstream: Option<crate::checkout::git::Commit> },
    Commit { commit: crate::checkout::git::Commit },
}

/// The land job's typed answer, encoded by the worker service.
#[derive(PartialEq, Eq, Debug)]
pub enum LandAnswer {
    Landed { commit: [u8; 32] },
    Conflict { files: Box<[Box<[u8]>]> },
    Stale { tip: Option<[u8; 32]> },
}

/// The finish job's typed answer, encoded by the worker service.
#[derive(PartialEq, Eq, Debug)]
pub enum FinishAnswer {
    Passed { commit: Option<[u8; 32]> },
    Refused { output: Box<[u8]>, cut: u64 },
    Changed { files: Box<[Box<[u8]>]> },
    Stale,
}

/// The edits and bounded unified diff of a documents push
/// (temper/docs/design/domain/documents/README.md, 4, *Admitted*).
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct DocumentsChange {
    pub files: Box<[EditedDocument]>,
    pub patch: Box<[u8]>,
    pub cut: u64,
}

#[derive(PartialEq, Eq, Hash, Debug)]
pub struct EditedDocument {
    pub name: Box<[u8]>,
    pub edit: DocumentEdit,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentEdit {
    Added,
    Changed,
    Removed,
}

/// A work's separate documents directory and the ref that holds its files
/// (temper/docs/design/domain/documents/README.md, 2 and 3).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DocumentsItem {
    pub tag: u64,
    pub name: Box<[u8]>,
    pub remote: Box<[u8]>,
    pub git: Option<Box<[u8]>>,
    pub identity: u32,
    pub account: Option<u64>,
    pub reference: Box<[u8]>,
    pub start: Option<[u8; 32]>,
    pub writable: bool,
    pub destination: Option<Box<[u8]>>,
}

/// A chat's file directories and waiting file metadata (temper/docs/design/domain/copies/files.md, 3.4).
pub use temper_worker_domain_checkout::files::{FilesItem, HandBounds, WaitingFile};

/// Entries still in the chat's hand directory and why (temper/docs/design/domain/copies/files.md, 4.1).
pub use temper_worker_domain_checkout::files::{Unhand, Unhanded};

/// The items a run works with (`domain/worker/hosted-runs.md`, 1.1). The checkout
/// that holds them is keyed by jig's workstream, the holding task's number.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Workspace {
    /// A run’s assigned mode; jobs ignore it.
    pub confined: bool,
    pub rerun: Option<u32>,
    pub hook_timeout_max_seconds: u32,
    pub repositories: Box<[Repository]>,
    pub documents: Option<DocumentsItem>,
    pub files: Option<FilesItem>,
}

/// A repository of a workspace. Names are compared byte for byte.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Repository {
    /// This task's saved-work branch, under this repository's prefix.
    pub save: Option<Box<[u8]>>,
    pub admit: bool,
    pub copy: bool,
    /// Deployment repository name, echoed in landed work.
    pub tag: u64,
    /// The directory it sits in, side by side with the workspace's others
    /// (`domain/worker/checkouts.md`), and what the agent calls it: one path
    /// component, unique within the workspace.
    pub name: Box<[u8]>,
    /// The forge's owner/name for guide reports, when the locator identifies it.
    pub qualified: Option<Box<str>>,
    /// The forge's address of the repository, never interpreted: the
    /// protocol layer maps it to a URL.
    pub remote: Box<[u8]>,
    /// The item's program, carried to checkout and never read.
    pub git: Option<Box<[u8]>>,
    pub start: Start,
    pub access: Access,
    /// Who the worker is to the forge for this repository, to read it and to
    /// push to it, and who commits to it: one of temper's application
    /// credentials, granted with the assignment, which the protocol layer
    /// maps to credentials and an author.
    pub identity: u32,
    /// The forge account whose entry of the identity's value authenticates git
    /// on this repository (protocol/channel.md, section 4); copied, never read.
    pub account: Option<u64>,
}

/// Where a repository's checkout starts.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Start {
    /// A base branch with each head merged into it in order and committed.
    Merged {
        branch: Box<[u8]>,
        heads: Box<[[u8; 32]]>,
    },
    Merge {
        branch: Box<[u8]>,
        base: [u8; 32],
    },
    /// Replay a copy's changes since `from` onto the exact commit `onto`.
    Replay {
        branch: Box<[u8]>,
        from: [u8; 32],
        onto: [u8; 32],
    },
    /// A base branch, made from the default branch if it does not exist yet.
    Base {
        branch: Box<[u8]>,
    },
    Branch {
        branch: Box<[u8]>,
    },
    /// A commit, by its object id: the full id in 32 bytes, as the protocol
    /// layer makes it of git's (a SHA-256 id as it is, a SHA-1 id followed by
    /// twelve zero bytes), compared and never looked inside.
    Commit {
        commit: [u8; 32],
    },
    /// Saved work, on the saved-work branch `branch`.
    Saved {
        branch: Box<[u8]>,
    },
}

/// Whether a repository may be written.
#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Access {
    /// Writable branch, fenced to the expected previous head.
    Writable {
        push: Box<[u8]>,
        expected: Option<[u8; 32]>,
        landing: Option<Box<[u8]>>,
        delivered: Option<[u8; 32]>,
        pin: Option<[u8; 32]>,
        offer: Option<Target>,
    },
    ReadOnly,
    CreateOnly {
        branch: Box<[u8]>,
    },
    /// Ordered branches that a prepare may create, and no others.
    Prefixes {
        branches: Box<[Box<[u8]>]>,
    },
}

/// A destination and its required previous head.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Target {
    pub branch: Box<[u8]>,
    pub expected: Option<[u8; 32]>,
}

/// What a run is told of a push.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Push {
    Conflicted {
        repository: u32,
        files: Box<[Box<[u8]>]>,
    },
    Done,
    /// A branch moved since the run started: no change of the run can land
    /// there.
    Moved,
    /// A push failed, and none moved.
    Failed {
        failure: PushFailure,
    },
    /// No repository had a change.
    Nothing,
}

/// What became of one repository in a push or a save.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::large_enum_variant, reason = "diagnostics stay inline with a fixed byte capacity")]
pub enum Landing {
    Conflicted {
        files: Box<[Box<[u8]>]>,
    },
    /// A failed invocation, with its typed reason and bounded diagnostics.
    Explained {
        failure: PushFailure,
    },
    /// Its change is on the branch, as `commit`, by its object id (as
    /// [`Start::Commit`]'s).
    Landed {
        commit: [u8; 32],
    },
    /// The branch moved since the run started: nothing was pushed.
    Moved,
    /// The push failed, and did not land: a retry may succeed.
    Failed,
    /// The forge refused the push: the identity's permissions, a protected
    /// branch, a hook. A retry will not do better.
    Refused,
    /// It had no change.
    Unchanged,
}

/// What the run read from one prepared checkout, without the guide's text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Guide {
    pub repository: Box<str>,
    pub commit: [u8; 32],
    pub path: Box<str>,
    pub digest: [u8; 32],
    pub bytes: u32,
    pub whole: bool,
}

/// What a run left on the forge: the repositories its pushes landed in, by
/// their deployment tags, ascending, each with the last commit landed
/// there (the head a pull request is to show); and its save, if one was made,
/// each repository's outcome in the assignment's order.
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct Work {
    pub landed: Box<[Landed]>,
    pub saved: Option<Box<[SavedRepository]>>,
    /// The writable documents directory's terminal save outcome, independent of repository saves.
    pub documents: Option<Box<Landing>>,
    pub replayed: Box<[Replayed]>,
    pub unhanded: Box<[Unhanded]>,
    pub unhanded_more: u32,
}

/// A replay that conflicted and kept the old copy.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Replayed {
    pub tag: u64,
    pub conflicts: Box<[Box<[u8]>]>,
}

/// One repository's save, named by tag with how its checkout started.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SavedRepository {
    pub tag: u64,
    pub from_saved: bool,
    pub landing: Landing,
}

/// A repository a run's pushes landed in: its deployment tag, and
/// the last commit landed there, checked unless it came by an unchecked save.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Landed {
    pub tag: u64,
    pub commit: [u8; 32],
    pub checked: bool,
}

/// Why a workspace could not be prepared, in temper's detail: what jig's
/// answer says as transient or permanent, naming the repository.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Preparation {
    /// The forge could not be reached, something failed on the worker's
    /// side, an operation ran out of time, or the workspace is held by
    /// another run of its workstream: a retry may work.
    Transient,
    /// The forge does not have what the assignment names for the repository
    /// named by `tag`: permanent until someone makes it.
    Missing { tag: u64, missing: Missing },
    /// The forge refused the identity of the repository named by `tag`:
    /// permanent until the identity's credentials or permissions change.
    Refused { tag: u64 },
    /// The head that did not merge into this repository's base.
    Conflicted { tag: u64, head: [u8; 32] },
}

/// What the forge does not have.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Missing {
    Repository,
    /// A branch to start from, or the default branch a base branch is to be
    /// made from.
    Branch,
    Commit,
}
