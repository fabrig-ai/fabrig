//! Charter model, effort and speed rules (domain/tasks/README.md, 3;
//! domain/engine/executors.md, 1).

use crate::{Model, RunPolicy, people};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::List;

/// Check a choice's models, efforts and speeds against the charter's policy, without
/// allocating its models. Templates use these before publishing their retained choice.
pub fn takes(models: &[Model], policy: &RunPolicy, choice: &tasks::LlmChoice) -> bool {
    if policy.resume && choice.named_later().is_some() {
        return false;
    }
    for group in choice.groups().into_iter().flatten() {
        if !takes_models(models, policy, group.main, group.subagents.unwrap_or_default()) {
            return false;
        }
    }
    true
}

fn takes_models(
    models: &[Model],
    policy: &RunPolicy,
    main: Option<tasks::ModelEffort>,
    subagents: &[tasks::ModelEffort],
) -> bool {
    if subagents.len() > skein_lib::length::usize_of(tasks::MODELS) {
        return false;
    }
    if let Some(main) = main
        && !takes_model(models, policy, main)
    {
        return false;
    }
    for chosen in subagents {
        if !takes_model(models, policy, *chosen) {
            return false;
        }
    }
    true
}

pub fn takes_model(models: &[Model], policy: &RunPolicy, chosen: tasks::ModelEffort) -> bool {
    let Some(configured) = models.get(usize::from(chosen.model)) else { return false };
    let Some(model) = charter_model(policy, &configured.name) else { return false };
    takes_effort_and_speed(model, chosen)
}

pub(crate) fn takes_effort_and_speed(model: &Model, chosen: tasks::ModelEffort) -> bool {
    let effort = match chosen.effort {
        Some(effort) => usize::from(effort) < model.efforts.len(),
        None => model.efforts.is_empty(),
    };
    let speed = match &chosen.speed {
        Some(speed) => Some(speed.as_bytes()),
        None => None,
    };
    effort && model.takes_speed(speed)
}

#[expect(clippy::manual_find, reason = "the strict subset iterates without a closure")]
pub fn charter_model<'policy>(policy: &'policy RunPolicy, name: &[u8]) -> Option<&'policy Model> {
    if policy.model.name.as_ref() == name {
        return Some(&policy.model);
    }
    for model in &policy.alternatives {
        if model.name.as_ref() == name {
            return Some(model);
        }
    }
    None
}

/// A party's LLM choice as tasks keeps it (domain/tasks/models.md, 1).
#[must_use]
pub fn party_choice(value: Option<&people::LlmChoice>) -> Option<tasks::LlmChoice> {
    let value = value?;
    let later = match &value.later {
        Some(later) => Some(tasks::LlmLater {
            main: main_effort(later.main),
            subagents: subagent_efforts(later.subagents.as_deref()),
        }),
        None => None,
    };
    Some(tasks::LlmChoice {
        account: value.account,
        main: main_effort(value.main),
        subagents: subagent_efforts(value.subagents.as_deref()),
        later,
    })
}

fn main_effort(value: Option<people::ModelEffort>) -> Option<tasks::ModelEffort> {
    Some(model_effort(value?))
}

fn subagent_efforts(values: Option<&[people::ModelEffort]>) -> Option<Box<[tasks::ModelEffort]>> {
    let values = values?;
    let mut result = List::with_capacity(u32::try_from(values.len()).expect("people bounds sub-agents"));
    for value in values {
        result.push(model_effort(*value)).expect("same number of sub-agents");
    }
    Some(result.into_boxed())
}

fn model_effort(value: people::ModelEffort) -> tasks::ModelEffort {
    tasks::ModelEffort { model: value.model, effort: value.effort, speed: value.speed }
}
