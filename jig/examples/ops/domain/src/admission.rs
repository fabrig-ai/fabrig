//! Root admission by variant and backlog (skein/docs/foundation/programming-model.md, 7.1–7.2).
use crate::{Domain, Event, Limits, step};
use jig_domain_core::engine;
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::Env;

pub use jig_domain_core::engine::Class;

/// Class an event by its variant and payload alone.
#[must_use]
pub fn class(event: &Event) -> Class {
    match event {
        Event::Jig(input) => engine::class(input),
        Event::Observability(event) => observability::class(event),
        Event::Infrastructure(event) => infrastructure::class(event),
        Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::Effect { .. }
        | Event::StagedCall { .. } => Class::New,
        Event::Store(_) => Class::Taken,
    }
}

/// Take admitted work at any backlog; new work and public reads meet the same watermark.
#[expect(clippy::result_large_err, reason = "the admission boundary returns the owned event")]
pub fn try_step(domain: &mut Domain, env: &Env<Limits>, event: Event) -> Result<(), Event> {
    if class(&event) != Class::Taken && !admits(domain, &env.limits) {
        return Err(event);
    }
    step(domain, env, event);
    Ok(())
}

/// What the root holds of admitted work, in entries (skein's programming-model.md, 7.1).
pub(crate) fn backlog(domain: &Domain) -> u64 {
    domain.journal.backlog()
}

/// New work enters while the journal runs and the backlog is under the watermark.
pub(crate) fn admits(domain: &Domain, limits: &Limits) -> bool {
    !domain.journal.stopped() && backlog(domain) < u64::from(limits.watermark)
}
