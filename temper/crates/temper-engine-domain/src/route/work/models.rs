//! A requested model, effort or speed outside the recipe's settings is ignored (domain/ways/README.md, 3).
use super::{Domain, core, people, tasks};
use crate::WorkLlm;
use alloc::boxed::Box;
use skein_lib::{List, Name, bytes};

type Ignored = Box<[Box<[u8]>]>;

pub(super) fn choice(
    domain: &Domain,
    executor: tasks::Executor,
    named: Option<&WorkLlm>,
    resolved: Option<&tasks::LlmChoice>,
) -> (Option<tasks::LlmChoice>, Ignored) {
    let Some(named) = named else { return (resolved.cloned(), Box::new([])) };
    let mut ignored = List::with_capacity(3);
    let tasks::Executor::Agent { charter } = executor else {
        for (flag, value) in flags(named) {
            if let Some(value) = value {
                ignored
                    .push(bytes::concat(&[flag, b" ", value, b": this recipe runs no agent"]))
                    .expect("one line per model flag");
            }
        }
        return (None, ignored.into_boxed());
    };
    let engine = domain.engine.core();
    let Some(charter) = engine.charter(charter) else { return (None, Box::new([])) };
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
    let Some(index) = model_index(&engine.settings.models, &selected.name) else { return (None, ignored.into_boxed()) };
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

pub(super) fn party(value: tasks::LlmChoice) -> people::LlmChoice {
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
