//! A charter's brief room, by its host part's costs
//! (temper/docs/design/domain/agent/room.md, 4).

#[cfg(test)]
use jig_domain_core::settings::charter_room as engine;
use temper_engine_domain_forge::settings::{SizedValue, Value};
pub use temper_engine_domain_room::{
    BRIEF_ROOM, COPY_CHAT_CHARTER, Cost, HostPart, Measure, Refusal, Short, Unfit, WAKES, Wake, carried_charter,
};
use temper_engine_domain_room::{LimitChange, journal_run_bytes};

pub use temper_engine_domain_room::check_configured;
pub(crate) use temper_engine_domain_room::{
    ModelLimits, RUN_BYTES_SETTING, engine_refusal, engine_terms, engine_words,
};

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
