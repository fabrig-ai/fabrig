//! A charter's brief room, by its host part's costs
//! (temper/docs/design/domain/agent/room.md, 4).

use alloc::boxed::Box;
use jig_domain_core::settings::charter_room as engine;
use temper_engine_domain_forge::settings::{SizedValue, Value};
pub use temper_engine_domain_room::{
    BRIEF_ROOM, COPY_CHAT_CHARTER, Cost, HostPart, Measure, Refusal, Short, Unfit, WAKES, Wake, carried_charter,
};
use temper_engine_domain_room::{LimitChange, journal_run_bytes};

pub(crate) use temper_engine_domain_room::{ModelLimits, RUN_BYTES_SETTING};

pub(crate) fn limit_change(domain: &crate::Domain, kinds: &[crate::KindValue]) -> LimitChange {
    use jig_domain_core::settings::Setting;
    let stock = domain.stock_model_limits;
    let mut set_run_bytes = stock.run_bytes;
    for kind in kinds {
        if (Setting::Application { kind: kind.kind, scope: kind.scope, number: kind.number }) == RUN_BYTES_SETTING
            && let Value::Limits(overrides) = &kind.value.value
        {
            set_run_bytes = journal_run_bytes(overrides, stock.run_bytes);
            break;
        }
    }
    let current_run_bytes =
        if let Some(SizedValue { value: Value::Limits(overrides), .. }) = domain.forge.setting(22, 0, 1) {
            journal_run_bytes(overrides, stock.run_bytes)
        } else {
            stock.run_bytes
        };
    LimitChange { stock, current_run_bytes, set_run_bytes }
}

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

pub(crate) fn engine_terms(host: &HostPart) -> engine::HostPart {
    engine::HostPart {
        bound: host.bound,
        least_brief: BRIEF_ROOM,
        allowance: host.allowance,
        fixed: cost(host.fixed),
        model: cost(host.model),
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

pub(crate) fn engine_refusal(failure: engine::Refusal) -> Refusal {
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

pub(crate) fn engine_words(failure: engine::Refusal) -> Box<[u8]> {
    match failure {
        engine::Refusal::Rendered(rendered) => {
            Short { charter: rendered.charter, wake: wake(rendered.wake), room: rendered.room, bound: rendered.bound }
                .words_with_minimum(rendered.least_brief)
        }
        engine::Refusal::Fixed(_) => engine_refusal(failure).words(),
    }
}

#[cfg(test)]
#[test]
fn engine_charter_room_refusals_keep_tempers_diagnostics() {
    let rendered = engine::Refusal::Rendered(engine::Rendered {
        charter: 5,
        wake: jig_domain_core::tasks::Reasons::FIRST,
        room: 2_047,
        bound: 51_717,
        least_brief: BRIEF_ROOM,
    });
    assert_eq!(
        &*engine_words(rendered),
        b"charter 5 on a first wake leaves its brief 2,047 bytes of its host part's 51,717; it needs at least 2,048",
    );
    let fixed = engine::Refusal::Fixed(engine::Fixed {
        charter: 5,
        wake: jig_domain_core::tasks::Reasons::FIRST,
        measure: engine::Measure::Owned,
        bytes: 66_012,
        allowance: 65_536,
        floor: 0,
    });
    assert_eq!(
        &*engine_words(fixed),
        b"charter 5 on a first wake is 66,012 bytes owned before its brief, past its allowance of 65,536; trim its text, parts or tool families",
    );
}

/// Trials fit their accounts, the family wire and one whole delivery (domain/trial.md, 3.1 and 6).
pub(crate) fn trial_rows(limits: &crate::Limits) -> u32 {
    let row = u32::try_from(size_of::<crate::TrialRow>()).expect("trial row size fits u32");
    let room = limits
        .journal
        .result_bytes
        .max(limits.journal.transcript_bytes)
        .checked_div(row)
        .expect("a trial row has fields");
    limits.accounts.accounts.min(64).min(room)
}

/// Approvals fit the wire and one whole delivery at the largest row (domain/forge/change/questions.md, 2).
pub(crate) fn approval_rows(limits: &crate::Limits, follows: usize) -> u32 {
    let row = u32::try_from(size_of::<crate::ApprovalRow>())
        .expect("approval row size fits u32")
        .saturating_add(limits.forge.name_bytes.saturating_mul(2))
        .saturating_add(u32::try_from(temper_engine_domain_forge::LOGGED_TITLE_BYTES).expect("bounded title"))
        .saturating_add(
            u32::try_from(size_of::<crate::ApprovalSet>())
                .expect("approval set size fits u32")
                .saturating_add(40)
                .saturating_mul(6),
        )
        .saturating_add(
            u32::try_from(size_of::<crate::ApprovalPerson>())
                .expect("approval person size fits u32")
                .saturating_add(64)
                .saturating_mul(16),
        );
    limits
        .journal
        .result_bytes
        .max(limits.journal.transcript_bytes)
        .saturating_sub(u32::try_from(follows).unwrap_or(u32::MAX))
        .checked_div(row)
        .expect("an approval row has fields")
        .min(32)
}
