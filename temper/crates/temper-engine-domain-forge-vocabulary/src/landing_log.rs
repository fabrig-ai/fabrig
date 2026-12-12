//! Pending landings and retained verdicts (temper/docs/design/domain/after-landing-storage.md, 1).
use crate::{LandingLog, LoggedChange, LoggedLanding, RecentLanding, SignOff};
use core::mem::size_of;

/// A logged title's UTF-8 byte bound (temper/docs/design/domain/after-landing-storage.md, 1).
pub const LOGGED_TITLE_BYTES: usize = 256;
/// Retained rows per repository, matching the store's recent list ceiling.
pub const RECENT_LANDINGS: u32 = 512;
/// Kept job attempts per repository, matching the store's list ceiling.
pub const RECENT_TIER_ATTEMPTS: u32 = 128;
/// Jobs kept from one forge run's attempt.
pub const ATTEMPTS_PER_READING: u32 = 16;
/// Shown rows per project, matching the `ChangesPanel` wire ceiling.
pub const SHOWN_RECENT_LANDINGS: u32 = temper_client_protocol_wire::v1::CEILINGS.changes_panel_landed_default;

/// A wall clock that moved backwards does not make an observation old.
#[must_use]
pub fn recent_at(at: skein_lib::Wall, now: skein_lib::Wall) -> bool {
    now.as_nanos().saturating_sub(at.as_nanos()) < crate::status::RECENT_SPAN.as_nanos()
}

pub(crate) fn row_bytes(row: &LandingLog) -> Option<u64> {
    let mut held =
        skein_lib::len_u64(row.landings.len()).checked_mul(u64::try_from(size_of::<LoggedLanding>()).ok()?)?;
    for landing in &row.landings {
        held = held.checked_add(skein_lib::len_u64(landing.branch.len()))?;
        held = held.checked_add(
            skein_lib::len_u64(landing.tiers.len()).checked_mul(u64::try_from(size_of::<crate::LoggedTier>()).ok()?)?,
        )?;
        for tier in &landing.tiers {
            held = held.checked_add(skein_lib::len_u64(tier.tier.len()))?;
            let whole = match &tier.verdict {
                crate::LoggedVerdict::Verifying => None,
                crate::LoggedVerdict::Cleared { whole, .. } | crate::LoggedVerdict::Red { whole, .. } => whole.as_ref(),
            };
            if let Some(execution) = whole {
                held = held.checked_add(skein_lib::len_u64(execution.run.url.len()))?;
            }
        }
        held = held.checked_add(
            skein_lib::len_u64(landing.changes.len()).checked_mul(u64::try_from(size_of::<LoggedChange>()).ok()?)?,
        )?;
        for change in &landing.changes {
            held = held.checked_add(skein_lib::len_u64(change.title.len()))?;
            held =
                held.checked_add(skein_lib::len_u64(crate::views::changes::work_title_bytes(change.work.as_ref())))?;
            held = held.checked_add(skein_lib::len_u64(change.fixes.len()).checked_mul(4)?)?;
            if let Some(words) = &change.goal_title {
                held = held.checked_add(skein_lib::len_u64(words.len()))?;
            }
            if let Some(words) = &change.draft {
                held = held.checked_add(skein_lib::len_u64(words.len()))?;
            }
            held = held.checked_add(
                skein_lib::len_u64(change.signed.len()).checked_mul(u64::try_from(size_of::<SignOff>()).ok()?)?,
            )?;
        }
    }
    if let Some(recent) = &row.recent_main {
        held = held.checked_add(skein_lib::len_u64(recent.branch.len()))?;
        held = held.checked_add(
            skein_lib::len_u64(recent.changes.len()).checked_mul(u64::try_from(size_of::<RecentLanding>()).ok()?)?,
        )?;
        for change in &recent.changes {
            held = held.checked_add(skein_lib::len_u64(change.title.len()))?;
            held =
                held.checked_add(skein_lib::len_u64(crate::views::changes::work_title_bytes(change.work.as_ref())))?;
            held = held.checked_add(
                skein_lib::len_u64(change.signed.len()).checked_mul(u64::try_from(size_of::<SignOff>()).ok()?)?,
            )?;
        }
    }
    held = held.checked_add(
        skein_lib::len_u64(row.attempts.len()).checked_mul(u64::try_from(size_of::<crate::TierAttempt>()).ok()?)?,
    )?;
    for attempt in &row.attempts {
        held = held
            .checked_add(skein_lib::len_u64(attempt.tier.len()))?
            .checked_add(skein_lib::len_u64(attempt.execution.run.url.len()))?
            .checked_add(skein_lib::len_u64(attempt.job.name.len()))?;
    }
    Some(held)
}
