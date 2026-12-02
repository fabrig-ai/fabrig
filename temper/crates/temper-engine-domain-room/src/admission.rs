//! Charter admission costs and refusal words at jig's boundary
//! (temper/docs/design/domain/agent/room.md, 4.4 and 4.5).

use super::{BRIEF_ROOM, Cost, HostPart, Measure, Refusal, Short, Unfit, Wake};
use alloc::boxed::Box;
use jig_domain_core::settings::charter_room as engine;

/// Check a configured charter with the same engine admission used during load and edits.
///
/// # Errors
/// The first bound the charter exceeds, rendered in temper's vocabulary.
pub fn check_configured(host: &HostPart, charter: &jig_domain_core::Charter) -> Result<(), Refusal> {
    match engine_terms(host).check(charter) {
        Ok(()) => Ok(()),
        Err(failure) => Err(engine_refusal(failure)),
    }
}

/// Translate the measured host costs into the engine’s charter admission terms.
#[must_use]
pub fn engine_terms(host: &HostPart) -> engine::HostPart {
    engine::HostPart {
        bound: host.bound,
        least_brief: BRIEF_ROOM,
        allowance: host.allowance,
        fixed: cost(host.fixed),
        model: cost(host.model),
        more: cost(host.more),
        speed: cost(host.speed),
        speed_alias: cost(host.speed_alias),
        always: cost(host.always),
        families: host.families.map(cost),
        asking: cost(host.asking),
        asking_settings: cost(host.asking_settings),
        declaration_override: host.declaration_override,
        inspect: host.inspect,
        modify: host.modify,
        shell: host.shell,
        agents: host.agents,
        floor: cost(host.floor),
        text: engine::RenderedText {
            instructions_end: 2,
            instructions_end_after_newline: 1,
            alternatives_frame: skein_lib::len_u64(b"run's main LLM, or pick from: .\n".len()),
            alternative_name_frame: 2,
            alternative_separator: 2,
            last_alternative_separator: 4,
        },
    }
}

const fn cost(cost: Cost) -> engine::Cost {
    engine::Cost { rendered: cost.rendered, owned: cost.owned, encoded: cost.encoded }
}

const fn wake(reasons: jig_domain_core::tasks::Reasons) -> Wake {
    if reasons.0 & jig_domain_core::tasks::Reasons::FIRST.0 != 0 { Wake::First } else { Wake::Later }
}

/// Translate the engine’s charter refusal into temper’s vocabulary.
#[must_use]
pub fn engine_refusal(failure: engine::Refusal) -> Refusal {
    match failure {
        engine::Refusal::Fixed(failure) => Refusal::Fixed(Unfit {
            charter: failure.charter,
            wake: wake(failure.wake),
            measure: match failure.measure {
                engine::Measure::Owned => Measure::Owned,
                engine::Measure::Encoded => Measure::Encoded,
            },
            bytes: failure.bytes,
            allowance: failure.allowance,
            floor: failure.floor,
        }),
        engine::Refusal::Rendered(failure) => Refusal::Rendered(Short {
            charter: failure.charter,
            wake: wake(failure.wake),
            room: failure.room,
            bound: failure.bound,
        }),
    }
}

/// Render a charter refusal with the bounds the engine checked.
#[must_use]
pub fn engine_words(failure: engine::Refusal) -> Box<[u8]> {
    match failure {
        engine::Refusal::Rendered(rendered) => {
            Short { charter: rendered.charter, wake: wake(rendered.wake), room: rendered.room, bound: rendered.bound }
                .words_with_minimum(rendered.least_brief)
        }
        engine::Refusal::Fixed(_) => engine_refusal(failure).words(),
    }
}
