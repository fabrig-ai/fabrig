//! Settings admission on resolved charters (temper/docs/design/domain/agent/room.md, 4.1).

use crate::{HostPart, Refusal};
use jig_domain_core_vocabulary::{
    Charter, Limits,
    settings::{self, Current, Edit, Item, Setting, Value, check, preview::Preview},
};
use skein_lib::List;

/// Assemble the named part to price, including any overlay and inherited capabilities.
/// The supplied limits are the ones the prospective charter will meet.
#[must_use]
pub fn carried_charter(current: &Current, number: u32, items: &[Item], limits: &Limits) -> Option<Charter> {
    Preview::new(current).charter_for_room(number, items, limits)
}

/// The two figures that can move jig's resolution of models.
#[derive(Clone, Copy, Hash, Debug)]
pub struct ModelLimits {
    pub alternatives: u32,
    pub run_bytes: u32,
}

pub const RUN_BYTES_SETTING: Setting = Setting::Application { kind: 22, scope: 0, number: 1 };

/// The stock figures and temper journal figures that a settings change can select.
#[derive(Clone, Copy, Debug)]
pub struct LimitChange {
    pub stock: ModelLimits,
    pub current_run_bytes: u32,
    pub set_run_bytes: u32,
}

impl LimitChange {
    /// Jig's limits as they would be at the next start.
    #[must_use]
    pub fn after(&self, current: Preview<'_>, items: &[Item], in_force: &Limits) -> Limits {
        let mut limits = *in_force;
        let jig = current.value(items, Setting::Limits);
        limits.settings.alternatives = if let Some(Value::Limits(overrides)) = jig {
            figure(overrides, b"core.settings.alternatives", self.stock.alternatives)
        } else {
            self.stock.alternatives
        };
        // The core reads temper's journal carrier as its run_bytes limit.
        limits.run_bytes = match check::edit(items, RUN_BYTES_SETTING) {
            Some(Edit::Reset | Edit::Removed) => self.stock.run_bytes,
            Some(Edit::Set(_)) => self.set_run_bytes,
            None => self.current_run_bytes,
        };
        limits
    }
}

/// Temper's journal value of jig's `run_bytes`, falling back to stock.
#[must_use]
pub fn journal_run_bytes(overrides: &[settings::Override], stock: u32) -> u32 {
    figure(overrides, b"root.journal.run_bytes", stock)
}

fn figure(overrides: &[settings::Override], name: &[u8], default: u32) -> u32 {
    for item in overrides {
        if item.name.as_ref() == name {
            return u32::try_from(item.value).unwrap_or(default);
        }
    }
    default
}

/// The first item refused, considering both live limits and next-start limits.
#[must_use]
pub fn settings_refusal(
    current: &Current,
    host: &HostPart,
    items: &[Item],
    limits: &Limits,
    change: &LimitChange,
) -> Option<(usize, Refusal)> {
    preview_refusal(Preview::new(current), host, items, limits, change)
}

#[must_use]
pub fn preview_refusal(
    current: Preview<'_>,
    host: &HostPart,
    items: &[Item],
    limits: &Limits,
    change: &LimitChange,
) -> Option<(usize, Refusal)> {
    let next = change.after(current, items, limits);
    let mut found = room_in(current, host, items, &next, change, true);
    if (next.settings.alternatives != limits.settings.alternatives || next.run_bytes != limits.run_bytes)
        && let Some(live) = room_in(current, host, items, limits, change, false)
        && earlier(live.0, found)
    {
        // Charter and model edits take effect now, even when new limits wait for restart.
        found = Some(live);
    }
    found
}

/// Check only the bounds that take effect at the next start.
#[must_use]
pub fn next_start_refusal(
    current: Preview<'_>,
    host: &HostPart,
    items: &[Item],
    limits: &Limits,
    change: &LimitChange,
) -> Option<(usize, Refusal)> {
    let next = change.after(current, items, limits);
    if next.run_bytes == limits.run_bytes && next.settings.alternatives == limits.settings.alternatives {
        return None;
    }
    room_in(current, host, items, &next, change, true)
}

fn room_in(
    current: Preview<'_>,
    host: &HostPart,
    items: &[Item],
    limits: &Limits,
    change: &LimitChange,
    prospective: bool,
) -> Option<(usize, Refusal)> {
    let mut first = None;
    let mut indirect_checked = false;
    for (index, item) in items.iter().enumerate() {
        if let Setting::Charter(number) = item.setting {
            if let Edit::Set(_) | Edit::Reset = &item.edit
                && let Some(charter) = current.charter_for_room(number, items, limits)
                && let Err(short) = host.check(&charter)
            {
                return Some((index, short));
            }
            if let Some(link) = current.charter_capabilities()
                && (number == link.source || number == link.target)
                && let Some(charter) = current.charter_for_room(link.target, items, limits)
                && let Err(short) = host.check(&charter)
            {
                return Some((index, short));
            }
        } else if !indirect_checked && moves_models(item.setting) {
            indirect_checked = true;
            for setting in current.offered(items).into_boxed() {
                let Setting::Charter(number) = setting else { continue };
                if let Some(charter) = current.charter_for_room(number, items, limits)
                    && let Err(short) = host.check(&charter)
                    && let Some(at) = indirect_cause(current, &charter, items, limits, change, prospective)
                    && earlier(at, first)
                {
                    first = Some((at, short));
                }
            }
        }
        if let Some((at, short)) = first
            && at == index
        {
            return Some((index, short));
        }
    }
    None
}

fn earlier(index: usize, found: Option<(usize, Refusal)>) -> bool {
    match found {
        Some((at, _)) => index < at,
        None => true,
    }
}

fn moves_models(setting: Setting) -> bool {
    if let Setting::Model(_) = setting { true } else { limit_item(setting) }
}

fn limit_item(setting: Setting) -> bool {
    setting == Setting::Limits || setting == RUN_BYTES_SETTING
}

fn indirect_cause(
    current: Preview<'_>,
    charter: &Charter,
    items: &[Item],
    limits: &Limits,
    change: &LimitChange,
    prospective: bool,
) -> Option<usize> {
    for (index, item) in items.iter().enumerate() {
        if !moves_models(item.setting) || (!prospective && limit_item(item.setting)) {
            continue;
        }
        // Price the full change; only for a refusal, omit each possible cause
        // to find the first item that moves this charter's resolution.
        let mut without = List::with_capacity(u32::try_from(items.len()).expect("bounded settings items"));
        for (at, kept) in items.iter().enumerate() {
            if at != index {
                without.push(kept.clone()).expect("bounded settings items");
            }
        }
        let without = without.as_slice();
        let limits = if limit_item(item.setting) { change.after(current, without, limits) } else { *limits };
        if current.charter_for_room(charter.number, without, &limits).as_ref() != Some(charter) {
            return Some(index);
        }
    }
    None
}
