//! Cleared revisions and current flake claims (finding-proofs.md, 11).
use crate::{Domain, Finding, FindingClaim, FindingKind, FindingProof, FindingState, FlakeTrials, LoggedVerdict};
use skein_forge::api::{Commit, Repository};
use skein_lib::{Set, Wall};

impl Domain {
    /// Repositories whose proofs must be reconsidered at start, even without a new landing.
    #[must_use]
    pub fn trial_repositories(&self) -> Set<Repository> {
        let mut repositories = Set::with_capacity(self.finding_rows().len());
        for (_, row) in self.finding_rows() {
            if live_trials(row).is_some()
                && let Some(signature) = &row.signature
            {
                repositories.insert(signature.repository).expect("one slot per trial repository");
            }
        }
        repositories
    }

    /// First cleared landing into the repository's base, after the cursor if supplied.
    /// Log order distinguishes landings observed in the same decision.
    #[must_use]
    pub fn cleared_trial_landing(
        &self,
        repository: Repository,
        since: Wall,
        after: Option<(Commit, Wall)>,
    ) -> Option<(Commit, Wall)> {
        let adopted = self.repository(repository)?;
        let log = self.landing_log(repository)?;
        let mut retained_cursor = false;
        if let Some((commit, _)) = after {
            for landing in &log.landings {
                if landing.commit == commit {
                    retained_cursor = true;
                    break;
                }
            }
        }
        let mut past_cursor = !retained_cursor;
        for landing in &log.landings {
            if let Some((commit, at)) = after {
                if !past_cursor {
                    past_cursor = landing.commit == commit;
                    continue;
                }
                if (!retained_cursor && landing.at <= at) || landing.commit == commit {
                    continue;
                }
            }
            if landing.at < since || landing.branch != adopted.landing {
                continue;
            }
            let verification = self.landing_verification(repository, &landing.commit);
            let mut cleared = true;
            for tier in &landing.tiers {
                match tier.verdict {
                    LoggedVerdict::Cleared { .. } => {}
                    LoggedVerdict::Verifying => cleared = false,
                    LoggedVerdict::Red { .. } => {
                        let mut repaired = false;
                        if let Some(row) = verification {
                            for judged in &row.tiers {
                                repaired |= judged.tier == tier.tier && judged.repaired.is_some();
                            }
                        }
                        cleared &= repaired;
                    }
                }
            }
            if cleared {
                return Some((landing.commit, landing.at));
            }
        }
        None
    }
}

/// The exact current claim whose automatic proof is still taking trial results.
#[must_use]
pub fn live_trials(row: &Finding) -> Option<(&FindingClaim, &FlakeTrials)> {
    if row.kind != FindingKind::Flake
        || row.state != FindingState::Claimed
        || row.closed()
        || row.ask.is_some()
        || row.proof() != FindingProof::Runs
        || row.signature.is_none()
    {
        return None;
    }
    let claim = row.claim.as_ref()?;
    let trials = row.trials.as_ref()?;
    if claim.integrated.is_some() && claim.number == trials.claim { Some((claim, trials)) } else { None }
}
