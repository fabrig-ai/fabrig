//! temper's application parts: what the
//! engine gives a run's workspace, beside jig's assignment, and what a run
//! left on the forge, beside jig's answer. In the domain they travel typed
//! beside jig's records; on the channel they are temper's bytes.

use alloc::boxed::Box;
pub use temper_domain_parts::{
    Access, CheckoutAddress, DocumentsItem, FilesItem, GitAddress, HandBounds, Landed, Landing, Missing, Preparation,
    PushDiagnostic, PushFailure, PushReason, Replayed, Repository, SaveDestination, SavedRepository, Start, Target,
    Unhand, Unhanded, WaitingFile, Work, Workspace,
};
pub use temper_worker_domain_checkout::{DocumentsSavePhase, goals};

/// Workspace items whose channel bytes did not decode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Undecodable;

/// A run's application read or report.
/// A check's report.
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
    /// A started dependency's landing.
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

/// An assignment's items do not decode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ItemsRefusal {
    Invalid,
    Version(jig_domain_host::Mismatch),
}

/// A job's command, request bytes and close asks, decoded by the service.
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

/// The immutable warm request.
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

/// The finish job asks for a check, a push, or both.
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

/// The immutable land job request.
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

/// The edits and bounded unified diff of a documents push.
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
