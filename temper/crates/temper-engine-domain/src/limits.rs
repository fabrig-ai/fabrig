//! Root backlog and document bounds (temper/docs/design/domain/root.md, 9).
use crate::domain::Domain;
pub use temper_engine_domain_limits::*;

/// What the root holds of admitted work, in entries (the draft's 4.1):
/// the journal's backlog, the work queue, openings and queued store answers.
pub(crate) fn backlog(domain: &Domain) -> u64 {
    domain
        .journal
        .backlog()
        .checked_add(u64::from(domain.work.len()))
        .expect("four u32 queue counts fit in u64")
        .checked_add(u64::from(domain.openings.len()))
        .expect("queued openings fit u64")
        .checked_add(u64::from(domain.store_answers.len()))
        .expect("five u32 queue counts fit in u64")
}

/// The whole trials document fits the family's row bound (domain/trial.md, 3.1 and 6).
pub(crate) fn trial_limits(limits: &Limits) -> temper_engine_domain_trials::Limits {
    temper_engine_domain_trials::Limits { rows: crate::room::trial_rows(limits) }
}
