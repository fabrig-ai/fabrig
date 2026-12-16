//! Resolve a recipe's names one part at a time (temper/docs/design/domain/ways/values.md, 1).
use super::{Ignored, Offer, WorkLlm, effort_index, ignore, model_index, speed_offered};
use crate::RECIPE_LLM;
use alloc::boxed::Box;
use jig_domain_core_vocabulary as core;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Name, bytes};
use temper_protocol_temper_dir::{WayLlm, WayModel, read_llm};

#[must_use]
pub fn recorded_models(recipe: &tasks::Recipe) -> Option<WayLlm> {
    for parameter in &recipe.parameters {
        if let tasks::Parameter::Bytes { name: RECIPE_LLM, value } = parameter {
            return read_llm(value).ok();
        }
    }
    None
}

/// Apply the work's flags before taking the recipe. Only the flags' drops are reported here.
#[must_use]
pub fn start_recipe_choice(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: Option<WayLlm>,
    flags: Option<&WorkLlm>,
) -> (Option<tasks::LlmChoice>, Ignored) {
    if named.is_none() && flags.is_none() {
        return (None, Box::new([]));
    }
    let mut named = named.unwrap_or(WayLlm { model: None, effort: None, speed: None, sub_agents: None, later: None });
    let mut ignored = List::with_capacity(3);
    if let Some(flags) = flags {
        overlay(catalogue, charter, models, &mut named, flags, &mut ignored);
    }
    let (kept, _) = recipe_choice(catalogue, charter, models, &named);
    (kept, ignored.into_boxed())
}

fn overlay(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &mut WayLlm,
    flags: &WorkLlm,
    ignored: &mut List<Box<[u8]>>,
) {
    if let Some(name) = &flags.model {
        if charter.model_named(name).is_none() {
            ignore(ignored, charter, b"--model", name, b"model");
        } else {
            match resolve(catalogue, charter, models, name) {
                Ok(_) => {
                    named.model = Some(name.clone());
                    named.effort = None;
                    named.speed = None;
                }
                Err(why) => {
                    ignored.push(bytes::concat(&[b"--model ", name, b": ", &why])).expect("one line per model flag");
                }
            }
        }
    }
    if flags.effort.is_none() && flags.speed.is_none() {
        return;
    }
    let first = &charter.model().name;
    let name = named.model.as_deref().unwrap_or(first);
    let index = match resolve(catalogue, charter, models, name) {
        Ok(index) => index,
        Err(_) => {
            let Ok(index) = resolve(catalogue, charter, models, first) else { return };
            // The recipe's effort and speed belonged to the model we couldn't keep.
            named.model = None;
            named.effort = None;
            named.speed = None;
            index
        }
    };
    let selected = catalogue.get(usize::from(index)).expect("a resolved catalogue index");
    if let Some(effort) = &flags.effort {
        if effort_index(selected, Some(effort)).is_some() {
            named.effort = Some(effort.clone());
        } else {
            ignore(ignored, charter, b"--effort", effort, b"effort");
        }
    }
    if let Some(speed) = &flags.speed {
        if speed_offered(selected, speed)
            && let Some(offered) = charter.model_named(&selected.name)
            && speed_offered(offered, speed)
        {
            named.speed = Some(speed.clone());
        } else {
            ignore(ignored, charter, b"--speed", speed, b"speed");
        }
    }
}

const MISSING: &[u8] = b"the deployment holds no such model";
const OUTSIDE: &[u8] = b"the authority allows no such model";

/// Take the parts this catalogue, settings charter and authority allow at this creation.
#[must_use]
pub fn recipe_choice(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &WayLlm,
) -> (Option<tasks::LlmChoice>, Ignored) {
    offered_choice(catalogue, charter, models, named)
}

fn offered_choice(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &WayLlm,
) -> (Option<tasks::LlmChoice>, Ignored) {
    // Two sets of one main and eight sub-agents, at most two notices per model.
    let mut ignored = List::with_capacity(36);
    let first = phase(catalogue, charter, models, named, Position::Main, &mut ignored);
    let later = if let Some(later) = &named.later {
        if charter.resume() {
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
            Some(tasks::LlmLater { main: later.main, subagents: later.subagents })
        }
    } else {
        None
    };
    let choice = tasks::LlmChoice { account: None, main: first.main, subagents: first.subagents, later };
    (tasks::LlmChoice::normalized(Some(choice)), ignored.into_boxed())
}

/// The producer and gates of a change keep whole choices (temper/docs/design/draft/archive/charter-models.md, 4).
pub(in crate::work) fn change_role_choice(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &WayLlm,
) -> Option<tasks::LlmChoice> {
    let mut kept = offered_choice(catalogue, charter, models, named).0?;
    if kept.main.is_none() {
        let first = charter.model();
        let index = resolve(catalogue, charter, models, &first.name).ok()?;
        let model = catalogue.get(usize::from(index)).expect("a resolved catalogue index");
        kept.main = Some(with_defaults(index, model, first));
    }
    if kept.subagents.is_none() {
        kept.subagents = Some(Box::new([]));
    }
    if super::check_change_choice(Some(charter), catalogue, models, &kept).is_none() { Some(kept) } else { None }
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
    subagents: Option<Box<[tasks::ModelEffort]>>,
}

fn phase(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &WayLlm,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> Phase {
    Phase {
        main: main(catalogue, charter, models, named, position, ignored),
        subagents: subagents(catalogue, charter, models, named.sub_agents.as_deref(), position.sub_agent(), ignored),
    }
}

fn main(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: &WayLlm,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> Option<tasks::ModelEffort> {
    if named.model.is_none() && named.effort.is_none() && named.speed.is_none() {
        return None;
    }
    let first = match position {
        Position::Main | Position::SubAgent => charter.model(),
        Position::Later | Position::LaterSubAgent => charter.later_model(),
    };
    let selected = named.model.as_deref().unwrap_or(&first.name);
    let index = match resolve(catalogue, charter, models, selected) {
        Ok(index) => index,
        Err(why) => {
            if named.model.is_some() {
                note(ignored, position, b"model", selected, &why);
            }
            return None;
        }
    };
    let offered = if selected == first.name.as_ref() {
        first
    } else {
        charter.model_named(selected).expect("a resolved model is offered by the charter")
    };
    let (kept, used) =
        overrides(catalogue, offered, index, named.effort.as_deref(), named.speed.as_deref(), position, ignored);
    if used || named.model.is_some() { Some(kept) } else { None }
}

fn subagents(
    catalogue: &[core::Model],
    charter: Offer<'_>,
    models: tasks::Models,
    named: Option<&[WayModel]>,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> Option<Box<[tasks::ModelEffort]>> {
    let named = named?;
    let mut subs = List::with_capacity(u32::try_from(named.len()).expect("bounded sub-agents"));
    for sub in named {
        match resolve(catalogue, charter, models, &sub.model) {
            Ok(index) => {
                let (kept, _) = overrides(
                    catalogue,
                    charter.model_named(&sub.model).expect("a resolved model is offered by the charter"),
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
    if named.is_empty() || !subs.is_empty() { Some(subs.into_boxed()) } else { None }
}

fn resolve(catalogue: &[core::Model], charter: Offer<'_>, models: tasks::Models, name: &[u8]) -> Result<u8, Box<[u8]>> {
    let Some(index) = model_index(catalogue, name) else { return Err(bytes::copy_of(MISSING)) };
    if charter.model_named(name).is_none() {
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
    offered: &core::Model,
    index: u8,
    effort: Option<&[u8]>,
    speed: Option<&[u8]>,
    position: Position,
    ignored: &mut List<Box<[u8]>>,
) -> (tasks::ModelEffort, bool) {
    let model = catalogue.get(usize::from(index)).expect("a resolved catalogue index");
    let mut kept = with_defaults(index, model, offered);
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
        if speed_offered(model, speed) && speed_offered(offered, speed) {
            kept.speed = Some(Name::from_checked(speed).expect("a declared speed is a bounded name"));
            used = true;
        } else {
            let why = bytes::concat(&[b"model ", &model.name, b" declares no such speed"]);
            note(ignored, position, b"speed", speed, &why);
        }
    }
    (kept, used)
}

fn with_defaults(index: u8, model: &core::Model, offered: &core::Model) -> tasks::ModelEffort {
    let effort = effort_index(model, offered.effort.as_deref()).or(effort_index(model, model.default_effort()));
    tasks::ModelEffort { model: index, effort, speed: None }
}

fn charter_name(charter: Offer<'_>) -> &[u8] {
    charter.name().unwrap_or(b"unnamed")
}

fn note(out: &mut List<Box<[u8]>>, position: Position, key: &[u8], value: &[u8], why: &[u8]) {
    out.push(bytes::concat(&[position.prefix(), key, b" ", value, b": ", why])).expect("room for each dropped part");
}
