//! Configured charter values and resolution (domain/engine/executors.md, 1).
use super::{CatalogueModel, Current, NamedOrders, Setting};
use crate::limits::PolicyBytes;
use crate::{Limits, Model};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::List;

pub use jig_domain_contract::parts::Document;

pub use jig_domain_contract::settings::{Charter, CharterLater, CharterPart};

/// Resolve names against the current catalogue (domain/engine/settings-catalogue.md, 1).
#[must_use]
pub fn resolved(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> Option<Charter> {
    resolution(charter, models, limits).0
}
/// Resolve only the charter's named choices, leaving its `rest` setting intact.
#[must_use]
pub fn named(charter: &Charter, models: &[CatalogueModel], _limits: &Limits) -> Option<Charter> {
    let value = named_part(charter, models);
    if orders_hold(&value) { Some(value) } else { None }
}

/// The named projection for room only, with an empty main in each order where
/// no named model survives. Models of the rest are not priced here.
#[must_use]
pub fn for_room(charter: &Charter, models: &[CatalogueModel], _limits: &Limits) -> Charter {
    named_part(charter, models)
}

#[must_use]
pub fn resolution(charter: &Charter, models: &[CatalogueModel], limits: &Limits) -> (Option<Charter>, u32) {
    let (value, omitted, _) = with_named_orders(charter, models, limits);
    (value, omitted)
}

/// Resolve all lists and keep the order prefixes before appending the rest.
#[must_use]
pub fn with_named_orders(
    charter: &Charter,
    models: &[CatalogueModel],
    limits: &Limits,
) -> (Option<Charter>, u32, NamedOrders) {
    let mut value = named_part(charter, models);
    let policy = &value.policy;
    let named = NamedOrders {
        first: order_count(policy.order(false)),
        later: match &policy.later {
            Some(_) => Some(order_count(policy.order(true))),
            None => None,
        },
    };
    let mut omitted = 0;
    if charter.rest {
        let mut rest = Rest {
            size: PolicyBytes::policy(&value.policy),
            alternatives: limits.settings.alternatives,
            run_bytes: u64::from(limits.run_bytes),
        };
        omitted = rest.append(&mut value.policy.model, &mut value.policy.alternatives, models);
        if let Some(later) = &mut value.policy.later {
            rest.append(&mut later.model, &mut later.alternatives, models);
        }
    }
    if orders_hold(&value) { (Some(value), omitted, named) } else { (None, omitted, named) }
}

impl Current {
    /// Count named models in the cached resolution, without reassembling the charter or catalogue.
    #[must_use]
    pub fn named_orders(&self, number: u32) -> Option<NamedOrders> {
        let resolved = &self.resolved.get(&number)?.policy;
        let setting = Setting::Charter(number);
        let overlay = self.overlay(setting);
        let policy = if overlay.is_some() { self.default_value(setting)? } else { self.value(setting)? };
        let policy = &policy.as_charter()?.policy;
        let (mut main, mut alternatives) = policy.order(false);
        let mut later = policy.later.as_deref();
        if let Some(overlay) = overlay {
            main = overlay.model.as_ref().unwrap_or(main);
            alternatives = overlay.alternatives.as_deref().unwrap_or(alternatives);
            if let Some(phase) = &overlay.later {
                later = phase.as_deref();
            }
        }
        let first = named_prefix((main, alternatives), resolved.order(false));
        let later = match later {
            Some(phase) => Some(named_prefix((&phase.model, &phase.alternatives), resolved.order(true))),
            None => None,
        };
        Some(NamedOrders { first, later })
    }
}

// Resolution leaves surviving named models first, then appends only other names.
fn named_prefix((main, alternatives): (&Model, &[Model]), (head, tail): (&Model, &[Model])) -> u8 {
    let mut count = 0_u8;
    for model in core::iter::once(head).chain(tail) {
        if model.name != main.name && !names(alternatives, &model.name) {
            break;
        }
        count = count.checked_add(1).expect("bounded models");
    }
    count
}

fn order_count((main, alternatives): (&Model, &[Model])) -> u8 {
    if main.is_hole() {
        return 0;
    }
    u8::try_from(alternatives.len()).expect("bounded models").checked_add(1).expect("main position")
}

fn orders_hold(value: &Charter) -> bool {
    !value.policy.model.is_hole() && !value.policy.order(true).0.is_hole()
}

fn named_part(charter: &Charter, models: &[CatalogueModel]) -> Charter {
    let mut value = charter.clone();
    let policy = &mut value.policy;
    resolve_order(&mut policy.model, &mut policy.alternatives, models);
    resolve_subagents(&mut policy.subagents, models);
    if let Some(later) = &mut policy.later {
        resolve_order(&mut later.model, &mut later.alternatives, models);
        resolve_subagents(&mut later.subagents, models);
    }
    value
}

fn resolve_order(main: &mut Model, alternatives: &mut Box<[Model]>, models: &[CatalogueModel]) {
    let mut head = Model::hole();
    let mut tail = List::with_capacity(tasks::MODELS);
    for choice in core::iter::once(&*main).chain(alternatives.iter()) {
        if choice.name != head.name
            && !names(tail.as_slice(), &choice.name)
            && let Some(model) = resolve_model(choice, models)
        {
            if head.is_hole() {
                head = model;
            } else {
                tail.push(model).expect("unique catalogue models");
            }
        }
    }
    *main = head;
    *alternatives = tail.into_boxed();
}

fn resolve_subagents(subagents: &mut Option<Box<[Model]>>, models: &[CatalogueModel]) {
    if let Some(list) = subagents {
        let mut resolved = List::with_capacity(tasks::MODELS);
        for choice in &**list {
            if !names(resolved.as_slice(), &choice.name)
                && let Some(model) = resolve_model(choice, models)
            {
                resolved.push(model).expect("unique catalogue models");
            }
        }
        *list = resolved.into_boxed();
    }
}

fn resolve_model(choice: &Model, models: &[CatalogueModel]) -> Option<Model> {
    for row in models {
        if row.model.name != choice.name || row.withdrawn || row.model.is_hole() {
            continue;
        }
        let mut model = row.model.clone();
        if let Some(effort) = &choice.effort
            && model.efforts.contains(effort)
        {
            model.effort = Some(effort.clone());
        }
        if let Some(speed) = &choice.speed {
            if speed.as_ref() == tasks::STANDARD_SPEED {
                model.speed = None;
            } else if model.speed_named(speed).is_some() {
                model.speed = Some(speed.clone());
            }
        }
        return Some(model);
    }
    None
}

fn names(models: &[Model], name: &[u8]) -> bool {
    for model in models {
        if model.name.as_ref() == name {
            return true;
        }
    }
    false
}

/// The two orders share one stored policy budget. Named records of both
/// phases are priced before either order takes its rest. The settings check
/// accounts for charter parts separately from the rest fill.
struct Rest {
    size: Option<PolicyBytes>,
    alternatives: u32,
    run_bytes: u64,
}

impl Rest {
    fn append(&mut self, main: &mut Model, alternatives: &mut Box<[Model]>, rows: &[CatalogueModel]) -> u32 {
        let mut order = List::with_capacity(tasks::MODELS);
        for model in core::mem::replace(alternatives, Box::new([])) {
            order.push(model).expect("named order within catalogue bound");
        }
        let mut omitted = 0_u32;
        for number in 1..=tasks::MODELS {
            for row in rows {
                if row.number != number || row.withdrawn || row.model.is_hole() {
                    continue;
                }
                let model = &row.model;
                if model.name == main.name || names(order.as_slice(), &model.name) {
                    continue;
                }
                if let Some(size) = self.fit(model, !main.is_hole(), order.len()) {
                    self.size = Some(size);
                    if main.is_hole() {
                        main.clone_from(model);
                    } else {
                        order.push(model.clone()).expect("unique catalogue models");
                    }
                } else {
                    omitted = omitted.checked_add(1).expect("bounded catalogue models");
                }
            }
        }
        *alternatives = order.into_boxed();
        omitted
    }

    fn fit(&self, model: &Model, in_list: bool, alternatives: u32) -> Option<PolicyBytes> {
        if in_list && alternatives >= self.alternatives {
            return None;
        }
        let size = self.size?.with_model(model, in_list)?;
        let bytes = size.total()?;
        if bytes <= self.run_bytes { Some(size) } else { None }
    }
}
