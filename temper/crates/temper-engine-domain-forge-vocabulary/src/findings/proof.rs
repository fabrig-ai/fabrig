//! Kept proof, claims and evidence (temper/docs/design/domain/finding-proofs.md, 14).
use super::{Finding, FindingKind};
use alloc::boxed::Box;
use core::mem::size_of;
use skein_forge::api::{Commit, Repository};
use skein_lib::{Wall, len_u64};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FindingProof {
    Runs,
    Test,
    Person,
}

impl FindingProof {
    #[must_use]
    pub const fn word(self) -> &'static [u8] {
        match self {
            Self::Runs => b"runs",
            Self::Test => b"test",
            Self::Person => b"person",
        }
    }

    #[must_use]
    pub const fn default_for(kind: FindingKind) -> Self {
        match kind {
            FindingKind::Red | FindingKind::Flake => Self::Runs,
            FindingKind::Qa | FindingKind::Review => Self::Test,
            FindingKind::Feedback => Self::Person,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProofChoice {
    pub proof: FindingProof,
    pub why: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ClaimTest {
    pub repository: Repository,
    pub id: Box<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClaimIntegration {
    pub commit: Commit,
    pub at: Wall,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MissedSource {
    pub source: Box<[u8]>,
    /// None when the source is gone.
    pub run: Option<u64>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingClaim {
    pub number: u32,
    pub change: u64,
    pub pull: Option<u64>,
    pub repository: Repository,
    pub branch: Box<[u8]>,
    pub commits: Box<[Commit]>,
    pub test: Option<ClaimTest>,
    pub integrated: Option<ClaimIntegration>,
    pub sources: Box<[Box<[u8]>]>,
    pub missed: Box<[MissedSource]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FlakeRate {
    pub failed: u32,
    pub opportunities: u32,
    pub frozen: bool,
}

impl FlakeRate {
    /// Count one qualifying, previously uncounted run. Returns whether the rate changed.
    pub fn count_opportunity(&mut self, failed: bool) -> bool {
        if self.frozen {
            return false;
        }
        let Some(opportunities) = self.opportunities.checked_add(1) else { return false };
        let Some(failed) = self.failed.checked_add(u32::from(failed)) else { return false };
        self.opportunities = opportunities;
        self.failed = failed;
        true
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FlakeTrials {
    pub claim: u32,
    pub pinned: Option<Commit>,
    pub count: u32,
    pub passed: u32,
    pub cpu_ms: u64,
    pub job: Option<u64>,
    pub waited: bool,
    pub log: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingAsk {
    pub claim: u32,
    /// The party asked; None for the project's owners.
    pub asked: Option<u64>,
    pub since: Wall,
    pub due: Option<Wall>,
    pub raised: bool,
    pub why: Option<Box<[u8]>>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ProvedRun {
    pub source: Box<[u8]>,
    pub run: u64,
    pub test: Box<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProvedTrials {
    pub count: u32,
    pub commit: Commit,
    pub cpu_ms: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProvedPerson {
    pub party: u64,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ProofEvidence {
    Run(ProvedRun),
    Trials(ProvedTrials),
    Person(ProvedPerson),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FindingProved {
    pub claim: u32,
    pub at: Wall,
    pub evidence: ProofEvidence,
}

impl Finding {
    pub(crate) fn proof_bytes(&self) -> Option<u64> {
        let mut bytes = 0_u64;
        if let Some(ProofChoice { why: Some(why), .. }) = &self.proof {
            bytes = bytes.checked_add(len_u64(why.len()))?;
        }
        if let Some(claim) = &self.claim {
            bytes = bytes.checked_add(claim.owned_bytes()?)?;
        }
        if let Some(FlakeTrials { log: Some(log), .. }) = &self.trials {
            bytes = bytes.checked_add(len_u64(log.len()))?;
        }
        if let Some(FindingAsk { why: Some(why), .. }) = &self.ask {
            bytes = bytes.checked_add(len_u64(why.len()))?;
        }
        if let Some(FindingProved { evidence: ProofEvidence::Run(run), .. }) = &self.proved {
            bytes = bytes.checked_add(len_u64(run.source.len()))?.checked_add(len_u64(run.test.len()))?;
        }
        Some(bytes)
    }
}

impl FindingClaim {
    fn owned_bytes(&self) -> Option<u64> {
        let mut bytes = len_u64(self.branch.len());
        bytes = bytes.checked_add(len_u64(self.commits.len()).checked_mul(len_u64(size_of::<Commit>()))?)?;
        if let Some(test) = &self.test {
            bytes = bytes.checked_add(len_u64(test.id.len()))?;
        }
        bytes = bytes.checked_add(crate::boxed_slices_bytes(&self.sources)?)?;
        bytes = bytes.checked_add(len_u64(self.missed.len()).checked_mul(len_u64(size_of::<MissedSource>()))?)?;
        for missed in &self.missed {
            bytes = bytes.checked_add(len_u64(missed.source.len()))?;
        }
        Some(bytes)
    }
}
