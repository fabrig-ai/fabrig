//! A requested model, effort or speed outside the recipe's settings is ignored (domain/ways/README.md, 3).
use super::WorkLlm;
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{documents::Offered, people};
use skein_lib::{Decimal, List, Name, bytes};

mod offered;
mod recipe;

pub use offered::{Offer, Offers, View};

pub(super) use recipe::offered_choice;
pub use recipe::{recipe_choice, recorded_models, start_recipe_choice};

type Ignored = Box<[Box<[u8]>]>;

#[must_use]
pub fn choice(
    charter: Option<Offer<'_>>,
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
    let mut selected = charter.model();
    let mut used = false;
    if let Some(name) = &named.model {
        if let Some(model) = charter.model_named(name) {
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
            main: Some(tasks::ModelEffort { model: index, effort, speed }),
            subagents: Some(Box::new([])),
            later: None,
        })
    } else {
        None
    };
    (llm, ignored.into_boxed())
}

/// Check a named account after the start's model and effort have been resolved.
/// The project offer is the same one the person sees in `me` (domain/copies/README.md, 6).
#[must_use]
pub fn start_account(
    (choice, ignored): (Option<tasks::LlmChoice>, Ignored),
    charter: Option<Offer<'_>>,
    catalogue: &[core::Model],
    models: tasks::Models,
    offer: &[Offered],
    account: u32,
) -> (Option<tasks::LlmChoice>, Ignored) {
    let mut choice = match choice {
        Some(choice) if choice.names_all_members() => Some(choice),
        Some(_) | None => None,
    };
    if let Some(selected) = &mut choice
        && let Some(main) = selected.main
    {
        if account_offered(offer, main.model, account) {
            selected.account = Some(account);
            return (choice, ignored);
        }
    } else if let Some(charter) = charter
        && let Some(main) = recipe::first_offered_main(catalogue, charter, models, offer)
        && account_offered(offer, main.model, account)
    {
        let choice =
            tasks::LlmChoice { account: Some(account), main: Some(main), subagents: Some(Box::new([])), later: None };
        return (Some(choice), ignored);
    }
    let mut ignored = List::from_boxed(ignored);
    ignored.raise(4);
    let account = Decimal::of(u64::from(account));
    let line = bytes::concat(&[b"account ", account.as_bytes(), b": not offered for the starting model"]);
    ignored.push(line).expect("one account notice beside the three model flags");
    (choice, ignored.into_boxed())
}

fn account_offered(offer: &[Offered], model: u8, account: u32) -> bool {
    for row in offer {
        if row.model == model {
            return row.accounts.as_slice().contains(&account);
        }
    }
    false
}

fn flags(value: &WorkLlm) -> [(&'static [u8], Option<&[u8]>); 3] {
    [(b"--model", value.model.as_deref()), (b"--effort", value.effort.as_deref()), (b"--speed", value.speed.as_deref())]
}

fn ignore(out: &mut List<Box<[u8]>>, charter: Offer<'_>, flag: &[u8], value: &[u8], what: &[u8]) {
    let name = charter.name().unwrap_or(b"unnamed");
    out.push(bytes::concat(&[flag, b" ", value, b": charter ", name, b"'s settings offer no such ", what]))
        .expect("one line per model flag");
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
pub fn party(value: tasks::LlmChoice) -> Option<people::LlmChoice> {
    Some(people::LlmChoice {
        account: value.account,
        main: Some(model(value.main?)),
        subagents: Some(subagents(value.subagents?)),
        later: match value.later {
            Some(later) => {
                Some(people::LlmLater { main: Some(model(later.main?)), subagents: Some(subagents(later.subagents?)) })
            }
            None => None,
        },
    })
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
    charter: Option<Offer<'_>>,
    catalogue: &[core::Model],
    models: tasks::Models,
    role: &[u8],
    choice: &mut Option<tasks::LlmChoice>,
    ignored: &mut List<Box<[u8]>>,
) {
    let Some(named) = choice.as_ref() else { return };
    if !named.names_all_members() {
        *choice = None;
        return;
    }
    let Some((model, why)) = check_change_choice(charter, catalogue, models, named) else { return };
    let number = Decimal::of(u64::from(model));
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
    charter: Option<Offer<'_>>,
    catalogue: &[core::Model],
    allowed: tasks::Models,
    choice: &tasks::LlmChoice,
) -> Option<(u8, tasks::LlmFault)> {
    if let Some(fault) = check_change_models(charter, catalogue, allowed, choice.main?, choice.subagents.as_deref()?) {
        return Some(fault);
    }
    let later = choice.later.as_ref()?;
    if let Some(charter) = charter
        && charter.resume()
    {
        return Some((later.main?.model, tasks::LlmFault::Charter));
    }
    check_change_models(charter, catalogue, allowed, later.main?, later.subagents.as_deref()?)
}

fn check_change_models(
    charter: Option<Offer<'_>>,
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
    charter: Option<Offer<'_>>,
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
    let Some(model) = charter.model_named(&row.name) else { return Some(tasks::LlmFault::Charter) };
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
