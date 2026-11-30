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
        Event::Party(input) => input.class(),
        #[cfg(test)]
        Event::CoreForTest(event) => {
            if event.new_work() {
                Class::New
            } else {
                Class::Taken
            }
        }
        Event::Engine(input) => engine::class(input),
        Event::Timer(timer) => {
            if timer.new_work() {
                Class::New
            } else {
                Class::Taken
            }
        }
        Event::Observability(event) => observability_class(event),
        Event::Infrastructure(event) => infrastructure_class(event),
        Event::Host { input, .. } => input.class(),
        Event::Hosting(input) => input.class(),
        Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::Effect { .. }
        | Event::StagedCall { .. } => Class::New,
        Event::Restart { .. }
        | Event::Store(..)
        | Event::Released(..)
        | Event::ObservabilityTimer
        | Event::InfrastructureTimer
        | Event::ConnectorRead { .. }
        | Event::CallAnswered { .. } => Class::Taken,
    }
}

fn observability_class(event: &observability::Event) -> Class {
    use observability::{Event as O, SystemEvent as S};
    match event {
        O::System(event) => match event {
            S::HealthChanged { .. } | S::Alert { own: false, .. } => Class::New,
            S::Fact { .. } | S::Alert { own: true, .. } | S::ReadDone { .. } | S::Applied { .. } | S::Found { .. } => {
                Class::Taken
            }
        },
        O::Subscribe { .. } | O::Describe { .. } => Class::New,
        O::DocumentPrepare { .. }
        | O::DocumentForget { .. }
        | O::Document { .. }
        | O::ReadDocument { .. }
        | O::Close { .. }
        | O::Release { .. }
        | O::Judge { .. }
        | O::Read { .. }
        | O::LinkWatch { .. }
        | O::Unsubscribe { .. }
        | O::StartWatch { .. }
        | O::StopWatch { .. }
        | O::WakeWatch { .. }
        | O::WatchStep { .. }
        | O::ProcedureDelegateOutcome { .. }
        | O::Keep { .. }
        | O::Drop { .. }
        | O::Make { .. }
        | O::MakeEntry { .. }
        | O::Restore { .. }
        | O::RestoreDone
        | O::ReadAfresh
        | O::Restart
        | O::Ask(_)
        | O::Released(_)
        | O::StageEffect { .. }
        | O::WakeReleased { .. } => Class::Taken,
    }
}

fn infrastructure_class(event: &infrastructure::Event) -> Class {
    use infrastructure::{Event as I, SystemEvent as S};
    match event {
        I::System(event) => match event {
            S::Drift { .. } | S::ServiceDrift { .. } | S::EnvironmentDrift { .. } => Class::New,
            S::Service { .. } | S::Environment { .. } | S::Pool { .. } | S::Applied { .. } | S::Looked { .. } => {
                Class::Taken
            }
        },
        I::ApplicationPrepare { .. } | I::Describe { .. } => Class::New,
        I::ProcedureAdmission { .. }
        | I::ResourceChanged { .. }
        | I::ObservedServiceChanged { .. }
        | I::Closed { .. }
        | I::SendCloses
        | I::ProcedureDelegateOutcome { .. }
        | I::DocumentPrepare { .. }
        | I::DocumentForget { .. }
        | I::Document { .. }
        | I::ReadDocument { .. }
        | I::ApplicationDrop { .. }
        | I::Application { .. }
        | I::Close { .. }
        | I::Release { .. }
        | I::Names { .. }
        | I::Unnamed { .. }
        | I::StartProcedure { .. }
        | I::Procedure { .. }
        | I::DescribeProposal { .. }
        | I::KeepProposal { .. }
        | I::DropProposal { .. }
        | I::Keep { .. }
        | I::Drop { .. }
        | I::Make { .. }
        | I::MakeEntry { .. }
        | I::ResolveEntry { .. }
        | I::Restore { .. }
        | I::RestoreDone
        | I::ReadAfresh
        | I::Restart
        | I::Ask(_)
        | I::Released(_)
        | I::StageEffect { .. }
        | I::EffectOwner { .. } => Class::Taken,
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
