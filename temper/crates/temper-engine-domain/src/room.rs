//! A charter's brief room, by its host part's costs
//! (temper/docs/design/domain/agent/room.md, 4).

use jig_domain_core::{Charter, Limits, settings};
pub use temper_engine_domain_room::{BRIEF_ROOM, Cost, HostPart, Measure, Refusal, Short, Unfit, WAKES, Wake};

/// Resolve the charter the items would make, including any overlay and capability
/// inheritance. The supplied limits are the ones the prospective charter will meet.
#[must_use]
pub fn carried_charter(
    current: &settings::Current,
    number: u32,
    items: &[settings::Item],
    limits: &Limits,
) -> Option<Charter> {
    let charter = current.made_charter(number, false, items)?;
    let models = settings::catalogue::overlay(current, false, items);
    settings::charters::resolved(&charter, &models, limits)
}

/// Only these two figures affect jig's model resolution. The root uses the
/// running figures on restore, and the next start's overrides at an entrance.
#[derive(Clone, Copy, Hash, Debug)]
pub(crate) struct ModelLimits {
    pub(crate) alternatives: u32,
    pub(crate) run_bytes: u32,
}

pub(crate) const RUN_BYTES_SETTING: settings::Setting =
    settings::Setting::Application { kind: 22, scope: 0, number: 1 };

pub(crate) fn next_limits(
    domain: &crate::Domain,
    items: &[settings::Item],
    kinds: &[crate::KindValue],
    in_force: &Limits,
) -> Limits {
    let current = &domain.engine.core().current;
    let mut limits = *in_force;
    let stock = domain.stock_model_limits;
    let jig = settings::check::overlay_value(current, false, items, settings::Setting::Limits);
    limits.settings.alternatives = if let Some(settings::Value::Limits(overrides)) = jig {
        figure(overrides, b"core.settings.alternatives", stock.alternatives)
    } else {
        stock.alternatives
    };
    // The core reads temper's journal carrier as its run_bytes limit.
    limits.run_bytes = match settings::check::edit(items, RUN_BYTES_SETTING) {
        Some(settings::Edit::Reset | settings::Edit::Removed) => stock.run_bytes,
        Some(settings::Edit::Set(_)) => {
            let mut run_bytes = stock.run_bytes;
            for kind in kinds {
                if (settings::Setting::Application { kind: kind.kind, scope: kind.scope, number: kind.number })
                    == RUN_BYTES_SETTING
                    && let temper_engine_domain_forge::settings::Value::Limits(overrides) = &kind.value.value
                {
                    run_bytes = figure(overrides, b"root.journal.run_bytes", stock.run_bytes);
                    break;
                }
            }
            run_bytes
        }
        None => {
            if let Some(temper_engine_domain_forge::settings::SizedValue {
                value: temper_engine_domain_forge::settings::Value::Limits(overrides),
                ..
            }) = domain.forge.setting(22, 0, 1)
            {
                figure(overrides, b"root.journal.run_bytes", stock.run_bytes)
            } else {
                stock.run_bytes
            }
        }
    };
    limits
}

fn figure(overrides: &[settings::Override], name: &[u8], default: u32) -> u32 {
    for item in overrides {
        if item.name.as_ref() == name {
            return u32::try_from(item.value).unwrap_or(default);
        }
    }
    default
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
pub(crate) fn approval_rows(limits: &crate::Limits) -> u32 {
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
        .checked_div(row)
        .expect("an approval row has fields")
        .min(32)
}
