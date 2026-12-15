//! Configured charter requirements for fleet admission (domain/engine/fleet.md).
use crate::{Config, Limits};
use jig_domain_fleet::{CharterNeeds, ModelNeed, Needs};
use skein_lib::List;

/// Build the owned requirements used by the core for fleet admission.
///
/// `config` and `limits` must describe the same validated deployment used by
/// the core. This only projects its requirements; it does not validate
/// configuration. The result owns its charter list, models and model names and
/// can outlive `config`.
///
/// # Panics
/// The charter count must fit `limits.tasks.charters`, and each charter's
/// model count across its lists must fit a `u32`.
#[must_use]
pub fn configured(config: &Config, limits: &Limits) -> Needs {
    let mut charters = List::with_capacity(limits.tasks.charters);
    let fallback;
    let models = if config.defaults.models.is_empty() {
        fallback = super::catalogue::defaults(&config.settings);
        &fallback
    } else {
        &config.defaults.models
    };
    for charter in &config.defaults.charters {
        let mut inherited = None;
        if let Some(link) = config.charter_capabilities
            && link.target == charter.number
        {
            for source in &config.defaults.charters {
                if source.number == link.source {
                    let mut effective = charter.clone();
                    super::CharterCapabilities::inherit(&mut effective, source);
                    inherited = Some(effective);
                    break;
                }
            }
        }
        if let Some(charter) = super::charters::resolved(inherited.as_ref().unwrap_or(charter), models, limits) {
            charters.push(one(&charter, 1)).expect("configured charter count");
        }
    }
    Needs {
        charters: charters.into_boxed(),
        spend: config.defaults.rules.maximum_run_spend,
        message_bytes: limits.tasks.message_bytes,
        start_messages: limits.tasks.run_inbox,
        unacknowledged: config.hub_turns,
    }
}
#[must_use]
pub fn model(value: &crate::Model) -> ModelNeed {
    ModelNeed { endpoint: value.endpoint, name: value.name.clone(), window: value.window, output: value.output }
}
#[must_use]
pub fn one(charter: &crate::Charter, revision: u32) -> CharterNeeds {
    let policy = &charter.policy;
    let mut count = 0_u32;
    for list in policy.model_lists() {
        count = count.checked_add(u32::try_from(list.len()).expect("model list count")).expect("charter model count");
    }
    let mut models = List::with_capacity(count);
    for list in policy.model_lists() {
        for record in list {
            if !has_name(models.as_slice(), &record.name) {
                models.push(model(record)).expect("charter model count");
            }
        }
    }
    CharterNeeds {
        version: jig_domain_fleet::Version { charter: charter.number, revision },
        kinds: charter.hosts,
        models: models.into_boxed(),
        turns: policy.turns,
        time: policy.time,
        waiting: policy.waiting,
        change_reserve: if policy.modify { Some(policy.reserve_time) } else { None },
    }
}

fn has_name(models: &[ModelNeed], name: &[u8]) -> bool {
    for model in models {
        if model.name.as_ref() == name {
            return true;
        }
    }
    false
}
