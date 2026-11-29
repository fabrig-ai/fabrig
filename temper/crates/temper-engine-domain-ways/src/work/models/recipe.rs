//! Resolve a recipe's names one part at a time (temper/docs/design/domain/ways/README.md, 3).
use super::{Ignored, effort_index, model_index, offered, speed_offered};
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_tasks as tasks;
use skein_lib::{List, Name, bytes};
use temper_protocol_temper_dir::WayLlm;

const MISSING: &[u8] = b"the deployment holds no such model";
const OUTSIDE: &[u8] = b"the authority allows no such model";

/// Take the parts this catalogue, settings charter and authority allow at this creation.
#[must_use]
pub fn recipe_choice(
    tasks: &tasks::Domain,
    catalogue: &[core::Model],
    charter: &core::Charter,
    models: tasks::Models,
    named: &WayLlm,
) -> (Option<tasks::LlmChoice>, Ignored) {
    // Two sets of one main and eight sub-agents, at most two notices per model.
    let mut ignored = List::with_capacity(36);
    let first = phase(catalogue, charter, models, named, Position::Main, &mut ignored);
    let later = if let Some(later) = &named.later {
        if charter.policy.resume {
            ignored
                .push(bytes::concat(&[
                    b"later: charter ",
                    charter_name(charter),
                    b" resumes, so its runs take one choice",
                ]))
                .expect("room for each dropped part");
            None
        } else {
            let later = phase(catalogue, charter, models, later, Position::Later, &mut ignored);
            match later.main {
                Some(main) if later.used => Some(tasks::LlmLater { main, subagents: later.subagents }),
                Some(_) | None => None,
            }
        }
    } else {
        None
    };
    let choice = match first.main {
        Some(main) if first.used || later.is_some() => {
            let kept = tasks::LlmChoice { account: None, main, subagents: first.subagents, later };
            if tasks.check_llm(charter.number, models, &kept).is_ok() { Some(kept) } else { None }
        }
        Some(_) | None => None,
    };
    (choice, ignored.into_boxed())
}

#[derive(Clone, Copy)]
enum Position {
    Main,
    SubAgent,
    Later,
    LaterSubAgent,
}

impl Position {
    fn prefix(self) -> &'static [u8] {
        match self {
            Self::Main => b"",
            Self::SubAgent => b"sub-agent ",
            Self::Later => b"later ",
            Self::LaterSubAgent => b"later sub-agent ",
        }
    }

    fn sub_agent(self) -> Self {
        match self {
            Self::Main | Self::SubAgent => Self::SubAgent,
            Self::Later | Self::LaterSubAgent => Self::LaterSubAgent,
        }
    }
}

struct Phase {
    main: Option<tasks::ModelEffort>,
    subagents: Box<[tasks::ModelEffort]>,
    used: bool,
}

fn phase(
    catalogue: &[core::Model],
    charter: &core::Charter,
    models: tasks::Models,
    named: &WayLlm,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> Phase {
    let first = charter.policy.model.name.as_ref();
    let selected = named.model.as_deref().unwrap_or(first);
    let (main, used) = match resolve(catalogue, charter, models, selected) {
        Ok(index) => {
            let (kept, used) = overrides(
                catalogue,
                charter,
                index,
                named.effort.as_deref(),
                named.speed.as_deref(),
                position,
                ignored,
            );
            (Some(kept), used || named.model.is_some())
        }
        Err(why) => {
            if named.model.is_some() {
                note(ignored, position, b"model", selected, &why);
            }
            let fallback = if selected == first {
                None
            } else if let Ok(index) = resolve(catalogue, charter, models, first) {
                let model = catalogue.get(usize::from(index)).expect("a resolved catalogue index");
                Some(with_defaults(charter, index, model))
            } else {
                None
            };
            (fallback, false)
        }
    };
    let mut subs = List::with_capacity(8);
    let position = position.sub_agent();
    for sub in &named.sub_agents {
        match resolve(catalogue, charter, models, &sub.model) {
            Ok(index) => {
                let (kept, _) = overrides(
                    catalogue,
                    charter,
                    index,
                    sub.effort.as_deref(),
                    sub.speed.as_deref(),
                    position,
                    ignored,
                );
                subs.push(kept).expect("the reader bounds sub-agents");
            }
            Err(why) => note(ignored, position, b"model", &sub.model, &why),
        }
    }
    let used = used || !subs.is_empty();
    Phase { main, subagents: subs.into_boxed(), used }
}

fn resolve(
    catalogue: &[core::Model],
    charter: &core::Charter,
    models: tasks::Models,
    name: &[u8],
) -> Result<u8, Box<[u8]>> {
    let Some(index) = model_index(catalogue, name) else { return Err(bytes::copy_of(MISSING)) };
    if offered(charter, name).is_none() {
        return Err(bytes::concat(&[b"charter ", charter_name(charter), b"'s settings offer no such model"]));
    }
    if let tasks::Models::Named(bits) = models
        && bits.checked_shr(u32::from(index)).unwrap_or(0) & 1 == 0
    {
        return Err(bytes::copy_of(OUTSIDE));
    }
    Ok(index)
}

fn overrides(
    catalogue: &[core::Model],
    charter: &core::Charter,
    index: u8,
    effort: Option<&[u8]>,
    speed: Option<&[u8]>,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> (tasks::ModelEffort, bool) {
    let model = catalogue.get(usize::from(index)).expect("a resolved catalogue index");
    let mut kept = with_defaults(charter, index, model);
    let mut used = false;
    if let Some(effort) = effort {
        if let Some(index) = effort_index(model, Some(effort)) {
            kept.effort = Some(index);
            used = true;
        } else {
            let why = bytes::concat(&[b"model ", &model.name, b" declares no such effort"]);
            note(ignored, position, b"effort", effort, &why);
        }
    }
    if let Some(speed) = speed {
        if speed_offered(model, speed) {
            kept.speed = Some(Name::from_checked(speed).expect("a declared speed is a bounded name"));
            used = true;
        } else {
            let why = bytes::concat(&[b"model ", &model.name, b" declares no such speed"]);
            note(ignored, position, b"speed", speed, &why);
        }
    }
    (kept, used)
}

fn with_defaults(charter: &core::Charter, index: u8, model: &core::Model) -> tasks::ModelEffort {
    let offered = offered(charter, &model.name).expect("the model is offered by the charter");
    let effort = effort_index(model, offered.effort.as_deref()).or(effort_index(model, model.default_effort()));
    tasks::ModelEffort { model: index, effort, speed: None }
}

fn charter_name(charter: &core::Charter) -> &[u8] {
    charter.name.as_deref().unwrap_or(b"unnamed")
}

fn note(out: &mut List<Box<[u8]>>, position: Position, key: &[u8], value: &[u8], why: &[u8]) {
    out.push(bytes::concat(&[position.prefix(), key, b" ", value, b": ", why])).expect("room for each dropped part");
}
