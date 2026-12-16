//! The application's typed asks and answers (temper/docs/design/domain/forge/reds.md, 5.4 and 5.6;
//! temper/docs/design/domain/worker/checkouts.md, A landed dependency's catch-up).
use alloc::boxed::Box;
use skein_lib::Token;
pub use temper_engine_domain_forge::change_claims::{AdmitClaims, ClaimLine};
pub use temper_protocol_ways::goals;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RunRed {
    pub key: Box<[u8]>,
    pub head: Box<[u8]>,
}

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

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    Reds,
    Results(CheckResults),
    CheckOfferWay {
        tag: u64,
        branch: Box<[u8]>,
        way: Option<Box<[u8]>>,
    },
    /// Admit just this standalone create after keeping the proposed write durably.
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
        copy: Box<temper_engine_domain_forge::CopyPush>,
        goals: goals::Delivery,
        documents: Option<crate::DocumentsChange>,
        documents_parent: Option<[u8; 32]>,
        claims: Option<Box<AdmitClaims>>,
        merge_base: Option<[u8; 32]>,
        finish_hook: bool,
    },
    Landed {
        head: [u8; 32],
    },
    Documents(temper_engine_domain_forge::CopyLanding, Option<temper_engine_domain_forge::DocumentsSavePhase>),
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

/// The address of an application ask and its answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Asking {
    pub channel: Token,
    pub run: Token,
    pub attempt: Token,
    pub number: u64,
}

pub const NO_LIVE_FILE_ATTEMPT: &[u8] = b"no live attempt of this chat asks for files";

#[derive(PartialEq, Eq, Hash, Debug)]
pub enum Answer {
    Admitted,
    PublicationAdmitted,
    Kept,
    Landed,
    Unlanded,
    Unadmitted { words: Box<[u8]> },
    Offered { number: u32, way: Option<Box<[u8]>>, standing: bool },
    Reds { reds: Box<[RunRed]>, watch: Box<[Box<[u8]>]> },
    Piece { bytes: Box<[u8]> },
    Handed { number: u64 },
    NotWaiting,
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
