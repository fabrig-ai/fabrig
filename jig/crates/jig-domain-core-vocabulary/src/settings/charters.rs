//! Configured charter values and resolution (domain/engine/executors.md, 1).
use super::CatalogueModel;
use crate::Limits;
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::List;

pub use jig_domain_contract::parts::Document;

pub use jig_domain_contract::settings::{Charter, CharterPart};

/// Resolve names against the current catalogue (domain/engine/settings-catalogue.md, 1).
#[must_use]
pub fn resolved(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> Option<Charter> {
    resolution(charter, models, limits).0
}
/// Resolve only the charter's named choices, leaving its `rest` setting intact.
#[must_use]
pub fn named(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> Option<Charter> {
    resolve(charter, models, limits, false).0
}

/// The named projection for room only, with an empty main if no named model survives.
/// The host still counts its frame; a main from the rest is not priced here.
#[must_use]
pub fn for_room(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> Charter {
    if let Some(named) = named(charter, models, limits) {
        return named;
    }
    let mut charter = charter.clone();
    charter.policy.model = crate::Model::hole();
    charter.policy.alternatives = Box::new([]);
    charter
}

#[must_use]
pub fn resolution(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> (Option<Charter>, u32) {
    resolve(charter, models, limits, charter.rest)
}

fn resolve(
    charter: &Charter,
    models: &[CatalogueModel],
    limits: &Limits,
    include_rest: bool,
) -> (Option<Charter>, u32) {
    let mut candidates = List::with_capacity(tasks::MODELS);
    for named in core::iter::once(&charter.policy.model).chain(charter.policy.alternatives.iter()) {
        for model in models {
            if model.model.name == named.name
                && !model.withdrawn
                && !model.model.is_hole()
                && !candidates.as_slice().contains(&model.number)
            {
                candidates.push(model.number).expect("unique catalogue candidates");
            }
        }
    }
    let named = candidates.len();
    if include_rest {
        for number in 1..=tasks::MODELS {
            for model in models {
                if model.number == number
                    && !model.withdrawn
                    && !model.model.is_hole()
                    && !candidates.as_slice().contains(&number)
                {
                    candidates.push(number).expect("unique catalogue candidates");
                }
            }
        }
    }
    let mut chosen = List::with_capacity(tasks::MODELS);
    let mut main = None;
    let instructions = &charter.policy.instructions;
    let mut omitted = 0_u32;
    for (at, number) in candidates.as_slice().iter().enumerate() {
        let rest = at >= skein_lib::length::usize_of(named);
        if rest && main.is_some() && chosen.len() >= limits.settings.alternatives {
            omitted = omitted.checked_add(1).expect("bounded candidates");
            continue;
        }
        let mut record = None;
        for model in models {
            if model.number == *number {
                record = Some(&model.model);
                break;
            }
        }
        let mut model = record.expect("candidate catalogue row").clone();
        if !rest {
            for named in core::iter::once(&charter.policy.model).chain(charter.policy.alternatives.iter()) {
                if named.name == model.name {
                    if let Some(effort) = &named.effort
                        && model.efforts.contains(effort)
                    {
                        model.effort = Some(effort.clone());
                    }
                    if let Some(speed) = &named.speed {
                        if speed.as_ref() == tasks::STANDARD_SPEED {
                            model.speed = None;
                        } else if model.speed_named(speed).is_some() {
                            model.speed = Some(speed.clone());
                        }
                        // Before admission, an invalid override leaves the catalogue default in place.
                    }
                    break;
                }
            }
        }
        // Price the retained models by reference instead of cloning a trial
        // policy and all its alternatives for each candidate.
        if let Some(first) = &main {
            let before = chosen.len();
            chosen.push(model).expect("alternative room checked");
            if rest && !fits(instructions, first, chosen.as_slice(), limits.run_bytes) {
                chosen.truncate(before);
                omitted = omitted.checked_add(1).expect("bounded candidates");
            }
        } else if rest && !fits(instructions, &model, &[], limits.run_bytes) {
            omitted = omitted.checked_add(1).expect("bounded candidates");
        } else {
            main = Some(model);
        }
    }
    let Some(main) = main else { return (None, omitted) };
    let mut value = charter.clone();
    value.policy.model = main;
    value.policy.alternatives = chosen.into_boxed();
    (Some(value), omitted)
}

fn fits(instructions: &[u8], main: &crate::Model, alternatives: &[crate::Model], run_bytes: u32) -> bool {
    match crate::limits::policy_bytes(instructions, main, alternatives) {
        Some(bytes) => bytes <= u64::from(run_bytes),
        None => false,
    }
}
