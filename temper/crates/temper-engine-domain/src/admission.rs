//! Admission at the service boundary: new work waits at the watermark,
//! while completions of admitted work are always taken (skein's
//! `programming-model.md`, 7.1).
use crate::boundary::{Event, PartyInput, StoreInput};
use crate::domain::{Domain, admits, step};
use crate::limits::Limits;
use skein_lib::Env;

pub use temper_engine_domain_boundary::completes;

/// Hand new work back unchanged at the watermark. Store answers and released
/// continuations are always taken. Other completions wait only for earlier
/// hand-offs/store answers and, if they keep a payload, its slab slot.
#[expect(clippy::result_large_err, reason = "the service admission boundary returns the original event by value")]
pub fn try_step(domain: &mut Domain, env: &Env<Limits>, event: Event) -> Result<(), Event> {
    domain.changed();
    crate::domain::invalidate_input(domain, &event);
    match event {
        event @ Event::Store(
            StoreInput::Engine(_)
            | StoreInput::PartLoaded { .. }
            | StoreInput::Switched
            | StoreInput::Checkpointed { .. }
            | StoreInput::CheckpointRefused { .. },
        ) => {
            if domain.store_answers.is_empty() && domain.work.is_empty() {
                step(domain, env, event);
            } else {
                domain.store_answers.push(event);
            }
            Ok(())
        }
        event @ (Event::Store(
            StoreInput::Census(..)
            | StoreInput::MissingLink { .. }
            | StoreInput::Committed { .. }
            | StoreInput::Uncommitted { .. }
            | StoreInput::Loaded { .. }
            | StoreInput::Unloaded { .. },
        )
        | Event::LimitsRaised
        | Event::Resume) => {
            step(domain, env, event);
            Ok(())
        }
        Event::Restart { pending } => {
            step(domain, env, Event::Restart { pending });
            Ok(())
        }
        Event::Released(released) => {
            step(domain, env, Event::Released(released));
            Ok(())
        }
        Event::Party(PartyInput::PublicRead { reply, read }) => {
            if crate::limits::backlog(domain) >= u64::from(env.limits.public_watermark)
                || domain.public_reads >= env.limits.public_reads
            {
                crate::route::public::busy(domain, reply);
            } else {
                step(domain, env, Event::Party(PartyInput::PublicRead { reply, read }));
            }
            Ok(())
        }
        event @ (Event::Worker(_)
        | Event::Party(_)
        | Event::Account(_)
        | Event::Credential { .. }
        | Event::Forge(_)
        | Event::Setup { .. }
        | Event::Stop) => {
            let ordered = domain.work.is_empty() && domain.store_answers.is_empty();
            let admitted = if completes(&event) { ordered } else { admits(domain, &env.limits) };
            let keeps_payload = match &event {
                Event::Worker(input) => crate::link::keeps_payload(input),
                Event::Party(_)
                | Event::Account(_)
                | Event::Credential { .. }
                | Event::Forge(_)
                | Event::Setup { .. }
                | Event::Restart { .. }
                | Event::Stop
                | Event::Store(_)
                | Event::Released(_)
                | Event::LimitsRaised
                | Event::Resume => false,
            };
            if !admitted || keeps_payload && !crate::link::room(domain) {
                return Err(event);
            }
            step(domain, env, event);
            Ok(())
        }
    }
}
