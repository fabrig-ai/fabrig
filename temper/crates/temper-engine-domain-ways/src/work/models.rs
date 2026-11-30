//! A requested model, effort or speed outside the recipe's settings is ignored (domain/ways/README.md, 3).
use super::WorkLlm;
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_core_vocabulary::people;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Name, bytes};

mod recipe;

pub(super) use recipe::offered_choice;
pub use recipe::{recipe_choice, recorded_models, start_recipe_choice};

type Ignored = Box<[Box<[u8]>]>;

#[must_use]
pub fn choice(
    charter: Option<&core::Charter>,
    models: &[core::Model],
    executor: tasks::Executor,
    named: Option<&WorkLlm>,
    resolved: Option<&tasks::LlmChoice>,
) -> (Option<tasks::LlmChoice>, Ignored) {
    let Some(named) = named else { return (resolved.cloned(), Box::new([])) };
    let mut ignored = List::with_capacity(3);
    let tasks::Executor::Agent { .. } = executor else {
        for (flag, value) in flags(named) {
            if let Some(value) = value {
                ignored
                    .push(bytes::concat(&[flag, b" ", value, b": this recipe runs no agent"]))
                    .expect("one line per model flag");
            }
        }
        return (None, ignored.into_boxed());
    };
    let Some(charter) = charter else { return (None, Box::new([])) };
    let mut selected = &charter.policy.model;
    let mut used = false;
    if let Some(name) = &named.model {
        if let Some(model) = offered(charter, name) {
            selected = model;
            used = true;
        } else {
            ignore(&mut ignored, charter, b"--model", name, b"model");
        }
    }
    let Some(index) = model_index(models, &selected.name) else { return (None, ignored.into_boxed()) };
    let mut effort = effort_index(selected, selected.effort.as_deref());
    if let Some(name) = &named.effort {
        if let Some(index) = effort_index(selected, Some(name)) {
            effort = Some(index);
            used = true;
        } else {
            ignore(&mut ignored, charter, b"--effort", name, b"effort");
        }
    }
    let mut speed = None;
    if let Some(name) = &named.speed {
        if speed_offered(selected, name) {
            speed = Some(Name::from_checked(name).expect("an offered speed is a bounded name"));
            used = true;
        } else {
            ignore(&mut ignored, charter, b"--speed", name, b"speed");
        }
    }
    let llm = if used {
        Some(tasks::LlmChoice {
            account: None,
            main: tasks::ModelEffort { model: index, effort, speed },
            subagents: Box::new([]),
            later: None,
        })
    } else {
        None
    };
    (llm, ignored.into_boxed())
}

fn flags(value: &WorkLlm) -> [(&'static [u8], Option<&[u8]>); 3] {
    [(b"--model", value.model.as_deref()), (b"--effort", value.effort.as_deref()), (b"--speed", value.speed.as_deref())]
}

fn ignore(out: &mut List<Box<[u8]>>, charter: &core::Charter, flag: &[u8], value: &[u8], what: &[u8]) {
    let name = charter.name.as_deref().unwrap_or(b"unnamed");
    out.push(bytes::concat(&[flag, b" ", value, b": charter ", name, b"'s settings offer no such ", what]))
        .expect("one line per model flag");
}

#[expect(clippy::manual_find, reason = "step code reads the charter alternatives without a closure")]
fn offered<'a>(charter: &'a core::Charter, name: &[u8]) -> Option<&'a core::Model> {
    if charter.policy.model.name.as_ref() == name {
        return Some(&charter.policy.model);
    }
    for model in &charter.policy.alternatives {
        if model.name.as_ref() == name {
            return Some(model);
        }
    }
    None
}

fn model_index(models: &[core::Model], name: &[u8]) -> Option<u8> {
    for (at, model) in models.iter().enumerate() {
        if model.name.as_ref() == name {
            return Some(u8::try_from(at).expect("model index"));
        }
    }
    None
}

fn effort_index(model: &core::Model, name: Option<&[u8]>) -> Option<u8> {
    let name = name?;
    for (at, effort) in model.efforts.iter().enumerate() {
        if effort.as_ref() == name {
            return Some(u8::try_from(at).expect("effort index"));
        }
    }
    None
}

fn speed_offered(model: &core::Model, name: &[u8]) -> bool {
    if name == tasks::STANDARD_SPEED {
        return true;
    }
    for speed in &model.speeds {
        if speed.name.as_ref() == name {
            return true;
        }
    }
    false
}

#[must_use]
pub fn party(value: tasks::LlmChoice) -> people::LlmChoice {
    people::LlmChoice {
        account: value.account,
        main: model(value.main),
        subagents: subagents(value.subagents),
        later: match value.later {
            Some(later) => Some(people::LlmLater { main: model(later.main), subagents: subagents(later.subagents) }),
            None => None,
        },
    }
}

fn subagents(values: Box<[tasks::ModelEffort]>) -> Box<[people::ModelEffort]> {
    let mut out = List::with_capacity(u32::try_from(values.len()).expect("bounded sub-agents"));
    for value in values {
        out.push(model(value)).expect("one choice per sub-agent");
    }
    out.into_boxed()
}

fn model(value: tasks::ModelEffort) -> people::ModelEffort {
    people::ModelEffort { model: value.model, effort: value.effort, speed: value.speed }
}

/// Drop a change's role choice if the supplied charter, catalogue or authority refuses it.
pub fn filter_change_choice(
    charter: Option<&core::Charter>,
    catalogue: &[core::Model],
    models: tasks::Models,
    role: &[u8],
    choice: &mut Option<tasks::LlmChoice>,
    ignored: &mut List<Box<[u8]>>,
) {
    let Some(named) = choice.as_ref() else { return };
    let Some((model, why)) = check_change_choice(charter, catalogue, models, named) else { return };
    let number = skein_lib::Decimal::of(u64::from(model));
    let name = match catalogue.get(usize::from(model)) {
        Some(configured) if !configured.is_hole() => configured.name.as_ref(),
        Some(_) | None => number.as_bytes(),
    };
    let what = match why {
        tasks::LlmFault::Effort => b"effort for model".as_slice(),
        tasks::LlmFault::Speed => b"speed for model",
        tasks::LlmFault::Unconfigured | tasks::LlmFault::Charter | tasks::LlmFault::Authority => b"model",
        tasks::LlmFault::Procedure | tasks::LlmFault::Repeated => b"choice for model",
    };
    ignored
        .push(bytes::concat(&[
            b"Ignored ",
            role,
            b" llm: ",
            what,
            b" ",
            name,
            b" is not offered by its charter or authority.",
        ]))
        .expect("one notice per change role");
    *choice = None;
}

fn check_change_choice(
    charter: Option<&core::Charter>,
    catalogue: &[core::Model],
    allowed: tasks::Models,
    choice: &tasks::LlmChoice,
) -> Option<(u8, tasks::LlmFault)> {
    if let Some(fault) = check_change_models(charter, catalogue, allowed, choice.main, &choice.subagents) {
        return Some(fault);
    }
    let later = choice.later.as_ref()?;
    if let Some(charter) = charter
        && charter.policy.resume
    {
        return Some((later.main.model, tasks::LlmFault::Charter));
    }
    check_change_models(charter, catalogue, allowed, later.main, &later.subagents)
}

fn check_change_models(
    charter: Option<&core::Charter>,
    catalogue: &[core::Model],
    allowed: tasks::Models,
    main: tasks::ModelEffort,
    subagents: &[tasks::ModelEffort],
) -> Option<(u8, tasks::LlmFault)> {
    if let Some(why) = change_model_fault(charter, catalogue, allowed, main) {
        return Some((main.model, why));
    }
    for (at, chosen) in subagents.iter().enumerate() {
        for earlier in subagents.iter().take(at) {
            if earlier.model == chosen.model {
                return Some((chosen.model, tasks::LlmFault::Repeated));
            }
        }
        if let Some(why) = change_model_fault(charter, catalogue, allowed, *chosen) {
            return Some((chosen.model, why));
        }
    }
    None
}

fn change_model_fault(
    charter: Option<&core::Charter>,
    catalogue: &[core::Model],
    allowed: tasks::Models,
    chosen: tasks::ModelEffort,
) -> Option<tasks::LlmFault> {
    let Some(row) = catalogue.get(usize::from(chosen.model)) else { return Some(tasks::LlmFault::Unconfigured) };
    if row.is_hole() {
        return Some(tasks::LlmFault::Unconfigured);
    }
    // Effort positions are catalogue-wide; declared speeds are from the supplied charter version.
    let effort_ok = match chosen.effort {
        Some(effort) => usize::from(effort) < row.efforts.len(),
        None => row.efforts.is_empty(),
    };
    if !effort_ok {
        return Some(tasks::LlmFault::Effort);
    }
    let Some(charter) = charter else { return Some(tasks::LlmFault::Charter) };
    let Some(model) = offered(charter, &row.name) else { return Some(tasks::LlmFault::Charter) };
    if let Some(speed) = chosen.speed
        && !speed_offered(model, speed.as_bytes())
    {
        return Some(tasks::LlmFault::Speed);
    }
    if let Some(bit) = 1_u64.checked_shl(u32::from(chosen.model))
        && allowed.bits() & bit != 0
    {
        None
    } else {
        Some(tasks::LlmFault::Authority)
    }
}

#[cfg(test)]
mod change_tests;
