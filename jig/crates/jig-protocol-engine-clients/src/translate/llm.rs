//! LLM choices and `me`'s models. Request and preview indices use the catalogue's order;
//! task documents supply the resolved effort's name. Speeds are always named
//! (client/domain/contract/requests.md, 2; client/domain/contract/documents.md, 1; domain/tasks/README.md, 3).
use super::w;
use crate::Model;
use crate::generated::client as mapped;
use alloc::boxed::Box;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::authority::Models;
use jig_domain_core_vocabulary::documents as d;
use jig_domain_core_vocabulary::people as p;
use jig_domain_core_vocabulary::tasks as t;
use skein_lib::{List, Reader, bytes};

/// The current catalogue in numbered positions, including empty rows for holes
/// (jig/docs/design/domain/engine/settings-catalogue.md, 1).
#[must_use]
#[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
pub fn catalogue(models: &[jig_domain_core_vocabulary::settings::CatalogueModel]) -> Box<[Model]> {
    let mut highest = 0;
    for row in models {
        highest = highest.max(row.number);
    }
    assert!(highest <= t::MODELS, "catalogue numbers bounded by MODELS");
    let mut rows = List::with_capacity(highest);
    for _ in 0..highest {
        rows.push(Model {
            new_until: None,
            number: 0,
            source: jig_domain_core_vocabulary::settings::ModelSource::Stock,
            estimated: false,
            name: Box::default(),
            provider: None,
            window: 0,
            output: 0,
            efforts: Box::default(),
            effort: None,
            prices: crate::Prices { input: 0, cached: 0, cache_write: None, output: 0, unit: 0 },
            description: None,
            shown: None,
            picker: false,
            speeds: Box::default(),
            speed: None,
        })
        .expect("one row per catalogue position");
    }
    for row in models {
        let at = row.number.checked_sub(1).expect("catalogue numbers start at one");
        let slot = rows.get_mut(at).expect("catalogue number at most highest");
        let model = &row.model;
        *slot = Model {
            new_until: match row.first_read {
                Some(at) => Some(skein_lib::Wall::from_nanos(
                    at.as_nanos().saturating_add(jig_domain_core_vocabulary::settings::catalogue::NEW_FOR.as_nanos()),
                )),
                None => None,
            },
            number: row.number,
            source: row.source,
            estimated: row.estimated,
            name: model.name.clone(),
            provider: if model.provider == 0 { None } else { Some(model.provider) },
            window: model.window,
            output: model.output,
            efforts: model.efforts.clone(),
            effort: match model.default_effort() {
                Some(effort) => Some(bytes::copy_of(effort)),
                None => None,
            },
            prices: crate::Prices {
                input: model.input_price,
                cached: model.cached_price,
                cache_write: model.cache_write_price,
                output: model.output_price,
                unit: model.price_unit,
            },
            description: row.description.clone(),
            shown: row.shown.clone(),
            picker: row.picker,
            speeds: model.speeds.clone(),
            speed: model.speed.clone(),
        };
    }
    rows.into_boxed()
}

/// A complete permission selector by names, preserving literal ALL even with 64 models.
#[must_use]
pub fn authority(value: Models, models: &[Model]) -> Option<w::ModelSet> {
    if value.is_all() {
        return Some(w::ModelSet::All);
    }
    let mut names = List::with_capacity(p::MODELS);
    for (at, model) in models.iter().enumerate() {
        if !model.name.is_empty()
            && value.bits() & (1_u64.checked_shl(u32::try_from(at).expect("bounded model index")).unwrap_or(0)) != 0
        {
            names.push(bytes::copy_of(&model.name)).expect("configured models");
        }
    }
    let mut names = names.into_boxed();
    names.sort_unstable();
    let mut rows = List::with_capacity(u32::try_from(names.len()).expect("model bound"));
    for name in names {
        rows.push(name).expect("same model count");
    }
    Some(w::ModelSet::Names(w::ModelSetNames { names: rows }))
}

/// Collect only names the ask uses; admission of unknown names follows people's replay lookup.
pub(super) fn requested(
    value: Option<w::ModelSet>,
    names: &mut List<Box<[u8]>>,
) -> Result<Option<p::Models>, super::Untranslatable> {
    let bad = super::Untranslatable { path: w::paths::MODEL_SET_NAMES_NAMES };
    Ok(match value {
        None => None,
        Some(w::ModelSet::All) => Some(p::Models::All),
        Some(w::ModelSet::Names(value)) => {
            let mut mask = 0_u64;
            for name in value.names.into_boxed() {
                if name.is_empty() {
                    return Err(bad);
                }
                let mut bit = None;
                for (at, previous) in names.iter().enumerate() {
                    if *previous == name {
                        bit = Some(at);
                        break;
                    }
                }
                let at = match bit {
                    Some(at) => at,
                    None => {
                        let at = skein_lib::length::usize_of(names.len());
                        if names.push(name).is_err() {
                            return Err(bad);
                        }
                        at
                    }
                };
                let bit = 1_u64.checked_shl(u32::try_from(at).expect("bounded model index")).unwrap_or(0);
                if mask & bit != 0 {
                    return Err(bad);
                }
                mask |= bit;
            }
            Some(p::Models::Named(mask))
        }
    })
}

/// Whether the configured models fit the core's indices and the wire's bounds.
pub(crate) fn fits(models: &[Model], limits: &w::Limits) -> bool {
    if models.len() > skein_lib::length::usize_of(limits.model_set_names_names)
        || models.len() > skein_lib::length::usize_of(t::MODELS)
        || models.len() > skein_lib::length::usize_of(limits.me_project_models)
    {
        return false;
    }
    for (at, model) in models.iter().enumerate() {
        if model.name.is_empty() {
            continue;
        }
        let name = model.name.len();
        if !skein_codec::text_is_valid(&model.name)
            || name > skein_lib::length::usize_of(jig_domain_core_vocabulary::MODEL_NAME_BYTES)
            || name > skein_lib::length::usize_of(limits.model_set_names_names_item)
            || name > skein_lib::length::usize_of(limits.me_model_name)
            || name > skein_lib::length::usize_of(limits.model_effort_model)
            || name > skein_lib::length::usize_of(limits.refusal_llm_model)
            || model.efforts.len() > skein_lib::length::usize_of(jig_domain_core_vocabulary::EFFORTS)
            || model.efforts.len() > skein_lib::length::usize_of(limits.me_model_efforts)
            || !speeds_fit(model, limits)
            || model.prices.unit == 0
            || model.prices.input == 0
            || model.prices.cached == 0
            || model.prices.cache_write == Some(0)
            || model.prices.output == 0
        {
            return false;
        }
        if let Some(description) = &model.description
            && (description.is_empty()
                || !skein_codec::text_is_valid(description)
                || description.len() > skein_lib::length::usize_of(jig_domain_core_vocabulary::MODEL_DESCRIPTION_BYTES)
                || description.len() > skein_lib::length::usize_of(limits.me_model_description_some))
        {
            return false;
        }
        if let Some(shown) = &model.shown
            && (shown.is_empty()
                || !skein_codec::text_is_valid(shown)
                || shown.len() > skein_lib::length::usize_of(limits.me_model_shown_some))
        {
            return false;
        }
        match &model.effort {
            Some(effort) => {
                if !model.efforts.contains(effort)
                    || effort.len() > skein_lib::length::usize_of(limits.me_model_effort_some)
                {
                    return false;
                }
            }
            None => {
                if !model.efforts.is_empty() {
                    return false;
                }
            }
        }
        for earlier in models.iter().take(at) {
            if earlier.name == model.name {
                return false;
            }
        }
        for effort in &model.efforts {
            if effort.is_empty()
                || !skein_codec::text_is_valid(effort)
                || effort.len() > skein_lib::length::usize_of(jig_domain_core_vocabulary::EFFORT_BYTES)
                || effort.len() > skein_lib::length::usize_of(limits.me_model_efforts_item)
                || effort.len() > skein_lib::length::usize_of(limits.model_effort_effort_some)
            {
                return false;
            }
        }
    }
    true
}

/// The core's offer, retaining configuration order and each model's candidate accounts.
pub fn models(offer: &[jig_domain_core_vocabulary::Offered], models: &[Model]) -> Result<List<w::MeModel>, w::Problem> {
    let mut rows = List::with_capacity(u32::try_from(offer.len()).expect("checked models"));
    for offered in offer {
        let model = models
            .get(usize::from(offered.model))
            .ok_or(w::Problem { path: w::paths::ME_MODEL_NAME, reason: skein_codec::Reason::Bound })?;
        if model.name.is_empty() {
            continue;
        }
        let mut efforts = List::with_capacity(u32::try_from(model.efforts.len()).expect("checked efforts"));
        for effort in &model.efforts {
            efforts.push(bytes::copy_of(effort)).expect("same capacity");
        }
        let speeds = offered_speeds(model)?;
        rows.push(w::MeModel {
            new_until: match model.new_until {
                Some(at) => Some(at.as_nanos()),
                None => None,
            },
            number: model.number,
            source: mapped::model_source_to_record(&model.source),
            estimated: model.estimated,
            name: bytes::copy_of(&model.name),
            provider: model.provider,
            window: model.window,
            output: model.output,
            efforts,
            effort: model.effort.clone(),
            shown: model.shown.clone(),
            accounts: offered.accounts.clone(),
            picker: model.picker,
            speeds,
            speed: model.speed.clone(),
            prices: mapped::me_prices_to_record(&model.prices),
            description: model.description.clone(),
        })
        .expect("same capacity");
    }
    Ok(rows)
}

fn speeds_fit(model: &Model, limits: &w::Limits) -> bool {
    if model.speeds.len() > skein_lib::length::usize_of(limits.me_model_speeds) {
        return false;
    }
    if let Some(speed) = &model.speed
        && (speed.len() > skein_lib::length::usize_of(limits.me_model_speed_some) || !has_speed(&model.speeds, speed))
    {
        return false;
    }
    for speed in &model.speeds {
        let Ok(record) = mapped::setting_speed_to_record(speed) else { return false };
        if speed.name.len() > skein_lib::length::usize_of(limits.model_effort_speed_some)
            || record.measure(limits).is_err()
        {
            return false;
        }
    }
    true
}

fn offered_speeds(model: &Model) -> Result<List<w::SettingSpeed>, w::Problem> {
    let mut speeds = List::with_capacity(u32::try_from(model.speeds.len()).expect("checked speeds"));
    for speed in &model.speeds {
        speeds.push(mapped::setting_speed_to_record(speed)?).expect("same capacity");
    }
    Ok(speeds)
}

fn has_speed(speeds: &[jig_domain_core_vocabulary::Speed], name: &[u8]) -> bool {
    for speed in speeds {
        if speed.name.as_ref() == name {
            return true;
        }
    }
    false
}

/// A task document already names each resolved effort; only the model number needs translation.
/// Its charter marks travel with the choice that is shown.
pub(super) fn task_choice(
    value: Option<&d::task_tree::TaskLlm>,
    models: &[Model],
) -> Result<(Option<w::LlmChoice>, Option<w::CharterGave>), w::Problem> {
    let Some(value) = value else { return Ok((None, None)) };
    let first = task_group(&value.first, models)?;
    let (later, later_main, later_subagents) = match &value.later {
        Some(later) => (Some(task_group(later, models)?), later.charter_main, later.charter_subagents),
        None => (None, false, false),
    };
    let main = value.first.charter_main;
    let subagents = value.first.charter_subagents;
    let charter_gave = if main || subagents || later_main || later_subagents {
        Some(w::CharterGave { main, subagents, later_main, later_subagents })
    } else {
        None
    };
    Ok((
        Some(w::LlmChoice { account: value.account, main: first.main, subagents: first.subagents, later }),
        charter_gave,
    ))
}

fn task_group(value: &d::task_tree::TaskLlmGroup, models: &[Model]) -> Result<w::LlmLater, w::Problem> {
    let mut subagents = List::with_capacity(u32::try_from(value.subagents.len()).expect("bounded sub-agents"));
    for item in &value.subagents {
        subagents.push(task_model(*item, models)?).expect("same capacity");
    }
    Ok(w::LlmLater { main: Some(task_model(value.main, models)?), subagents: Some(subagents) })
}

fn task_model(value: d::task_tree::TaskModel, models: &[Model]) -> Result<w::ModelEffort, w::Problem> {
    let model = configured_model(value.model, models)?;
    Ok(w::ModelEffort {
        model: bytes::copy_of(&model.name),
        effort: name_bytes(value.effort),
        speed: name_bytes(value.speed),
    })
}

/// A decision already carries its own model and effort names, even if they left the catalogue.
pub(super) fn decided_choice(value: Option<&t::DecidedLlm>) -> Option<w::LlmChoice> {
    let value = value?;
    let first = decided_group(value.main.as_ref(), value.subagents.as_deref());
    let later = match &value.later {
        Some(later) => Some(decided_group(later.main.as_ref(), later.subagents.as_deref())),
        None => None,
    };
    Some(w::LlmChoice { account: value.account, main: first.main, subagents: first.subagents, later })
}

fn decided_group(main: Option<&t::DecidedModel>, subagents: Option<&[t::DecidedModel]>) -> w::LlmLater {
    w::LlmLater {
        main: match main {
            Some(main) => Some(decided_model(main)),
            None => None,
        },
        subagents: match subagents {
            Some(subagents) => Some(decided_subagents(subagents)),
            None => None,
        },
    }
}

fn decided_subagents(selections: &[t::DecidedModel]) -> List<w::ModelEffort> {
    let mut subagents = List::with_capacity(u32::try_from(selections.len()).expect("bounded sub-agents"));
    for selection in selections {
        subagents.push(decided_model(selection)).expect("one per selection");
    }
    subagents
}

fn decided_model(value: &t::DecidedModel) -> w::ModelEffort {
    w::ModelEffort { model: value.model.clone(), effort: name_bytes(value.effort), speed: name_bytes(value.speed) }
}

/// A positional preview or proposed choice by its names in the current catalogue.
pub fn choice(value: Option<&t::LlmChoice>, models: &[Model]) -> Result<Option<w::LlmChoice>, w::Problem> {
    let Some(value) = value else {
        return Ok(None);
    };
    let first = choice_group(value.main, value.subagents.as_deref(), models)?;
    let later = match &value.later {
        Some(later) => Some(choice_group(later.main, later.subagents.as_deref(), models)?),
        None => None,
    };
    Ok(Some(w::LlmChoice { account: value.account, main: first.main, subagents: first.subagents, later }))
}
fn choice_group(
    main: Option<t::ModelEffort>,
    agents: Option<&[t::ModelEffort]>,
    models: &[Model],
) -> Result<w::LlmLater, w::Problem> {
    let main = match main {
        Some(main) => Some(model_effort(main, models)?),
        None => None,
    };
    let subagents = match agents {
        Some(agents) => {
            let mut subagents = List::with_capacity(u32::try_from(agents.len()).expect("bounded sub-agents"));
            for item in agents {
                subagents.push(model_effort(*item, models)?).expect("same capacity");
            }
            Some(subagents)
        }
        None => None,
    };
    Ok(w::LlmLater { main, subagents })
}
fn model_effort(value: t::ModelEffort, models: &[Model]) -> Result<w::ModelEffort, w::Problem> {
    let model = configured_model(value.model, models)?;
    let effort = match value.effort {
        Some(effort) => match model.efforts.get(usize::from(effort)) {
            Some(name) => Some(bytes::copy_of(name)),
            None => return Err(unknown_model()),
        },
        None => None,
    };
    Ok(w::ModelEffort { model: bytes::copy_of(&model.name), effort, speed: name_bytes(value.speed) })
}

fn name_bytes(name: Option<skein_lib::Name<32>>) -> Option<Box<[u8]>> {
    match name {
        Some(name) => Some(bytes::copy_of(name.as_bytes())),
        None => None,
    }
}

fn configured_model(model: u8, models: &[Model]) -> Result<&Model, w::Problem> {
    match models.get(usize::from(model)) {
        Some(model) if !model.name.is_empty() => Ok(model),
        Some(_) | None => Err(unknown_model()),
    }
}

fn unknown_model() -> w::Problem {
    w::Problem { path: w::paths::MODEL_EFFORT_MODEL, reason: skein_codec::Reason::Bound }
}

/// A choice naming a model or an effort configuration lacks is refused before the core sees the
/// ask, as a project mismatch is: by the model's name, and for a compound request the place of its
/// operation (client/domain/contract/requests.md, 2, and client/domain/contract/answers.md, 1).
pub(crate) fn refused(
    record: &w::Ask,
    models: &[Model],
    limits: &w::Limits,
) -> Result<Option<w::KeyedAnswer>, w::Problem> {
    let (at, found) = match record {
        w::Ask::Delegate(value) => (None, batch(value.tasks.as_ref(), models, limits)?),
        w::Ask::Create(value) => (None, batch(value.tasks.as_ref(), models, limits)?),
        w::Ask::Propose(value) => match &value.action {
            w::ProposeAction::Settings(value) => (None, settings_items(value.items.as_ref(), models, limits)?),
            w::ProposeAction::Batch(value) => (None, batch(value.tasks.as_ref(), models, limits)?),
            w::ProposeAction::Amendment(value) => (None, lacking(value.change.llm.as_ref(), models)),
        },
        w::Ask::Amend(value) => (None, lacking(value.change.llm.as_ref(), models)),
        w::Ask::Compound(value) => operations(value.operations.as_ref(), models, limits)?,
        w::Ask::ChangeSettings(value) => (None, settings_items(value.items.as_ref(), models, limits)?),
        w::Ask::ReadLists(_)
        | w::Ask::ChangeModel(_)
        | w::Ask::RemoveProject(_)
        | w::Ask::SetVisibility(_)
        | w::Ask::Rename(_)
        | w::Ask::PauseWorker(_)
        | w::Ask::MoveToNewest(_)
        | w::Ask::SetBudgets(_)
        | w::Ask::Restore(_)
        | w::Ask::MakeProject(_)
        | w::Ask::Talk(_)
        | w::Ask::Leave(_)
        | w::Ask::Message(_)
        | w::Ask::Answer(_)
        | w::Ask::Take(_)
        | w::Ask::HandBack(_)
        | w::Ask::Decide(_)
        | w::Ask::Measure(_)
        | w::Ask::Release(_)
        | w::Ask::Lift(_)
        | w::Ask::Stop(_)
        | w::Ask::Conclude(_)
        | w::Ask::Cancel(_)
        | w::Ask::MoveTask(_)
        | w::Ask::Seen(_)
        | w::Ask::EditNote(_)
        | w::Ask::DeleteNote(_)
        | w::Ask::ChangePolicy(_)
        | w::Ask::SetRoles(_)
        | w::Ask::MakeService(_)
        | w::Ask::ReissueService(_)
        | w::Ask::SignIn(_)
        | w::Ask::AccountChange(_)
        | w::Ask::SignOut(_)
        | w::Ask::SetPool(_)
        | w::Ask::Withdraw(_) => return Ok(None),
    };
    let Some(Lacking { model, why }) = found else {
        return Ok(None);
    };
    let refusal = w::Refusal::Llm(w::RefusalLlm { model, why });
    let answer = w::Final::Refused(w::Refused { refusal, at });
    let mut out = skein_lib::Writer::new(skein_lib::length::usize_of(answer.measure(limits)?));
    answer.write(limits, &mut out).expect("measured answer");
    let value = super::answers::owned(w::Owner::Jig, jig_client_protocol_wire::VERSION, out.finish());
    Ok(Some(value))
}
/// A model a choice names that configuration lacks, or whose effort its model lacks.
struct Lacking {
    model: Box<[u8]>,
    why: w::LlmWhy,
}
fn batch(bytes: &[u8], models: &[Model], limits: &w::Limits) -> Result<Option<Lacking>, w::Problem> {
    let mut reader = Reader::new(bytes);
    while let Some(piece) = piece(&mut reader)? {
        let task = w::NewTask::decode(limits, &mut Reader::new(&piece))?;
        if let Some(found) = lacking(task.llm.as_ref(), models) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}
fn operations(
    bytes: &[u8],
    models: &[Model],
    limits: &w::Limits,
) -> Result<(Option<u32>, Option<Lacking>), w::Problem> {
    let mut reader = Reader::new(bytes);
    let mut at = 0_u32;
    while let Some(piece) = piece(&mut reader)? {
        if let w::Operation::Amend(value) = w::Operation::decode(limits, &mut Reader::new(&piece))?
            && let Some(found) = lacking(value.change.llm.as_ref(), models)
        {
            return Ok((Some(at), Some(found)));
        }
        at = at.checked_add(1).ok_or(super::problem(skein_codec::Reason::Bound))?;
    }
    Ok((None, None))
}
fn piece(reader: &mut Reader<'_>) -> Result<Option<Box<[u8]>>, w::Problem> {
    match skein_codec::piece::split(reader) {
        Ok(value) => Ok(value),
        Err(_) => Err(super::problem(skein_codec::Reason::Malformed)),
    }
}
/// The first model of a choice that configuration lacks, or whose effort its model lacks.
fn lacking(choice: Option<&w::LlmChoice>, models: &[Model]) -> Option<Lacking> {
    let choice = choice?;
    if let Some(found) = lacking_group(choice.main.as_ref(), choice.subagents.as_ref(), models) {
        return Some(found);
    }
    let later = choice.later.as_ref()?;
    lacking_group(later.main.as_ref(), later.subagents.as_ref(), models)
}
fn lacking_group(
    main: Option<&w::ModelEffort>,
    subagents: Option<&List<w::ModelEffort>>,
    models: &[Model],
) -> Option<Lacking> {
    for item in main.into_iter().chain(subagents.into_iter().flatten()) {
        if let Err(why) = indices(item, models) {
            return Some(Lacking { model: bytes::copy_of(item.model.as_ref()), why });
        }
    }
    None
}

/// A named choice by the indices configuration's order gives its models and efforts; a name
/// configuration lacks is untranslatable, as the refusal above answers it first.
pub(crate) fn people(
    value: Option<w::LlmChoice>,
    models: &[Model],
    path: w::Path,
) -> Result<Option<p::LlmChoice>, super::Untranslatable> {
    let Some(value) = value else {
        return Ok(None);
    };
    let first = people_group(value.main.as_ref(), value.subagents.as_ref(), models, path)?;
    Ok(Some(p::LlmChoice {
        later: match &value.later {
            Some(later) => Some(people_group(later.main.as_ref(), later.subagents.as_ref(), models, path)?),
            None => None,
        },
        account: value.account,
        main: first.main,
        subagents: first.subagents,
    }))
}
fn people_group(
    main: Option<&w::ModelEffort>,
    agents: Option<&List<w::ModelEffort>>,
    models: &[Model],
    path: w::Path,
) -> Result<p::LlmLater, super::Untranslatable> {
    let main = match main {
        Some(main) => {
            let Ok(main) = indices(main, models) else { return Err(super::Untranslatable { path }) };
            Some(main)
        }
        None => None,
    };
    let subagents = match agents {
        Some(agents) => {
            let mut subagents = List::with_capacity(agents.len());
            for item in agents {
                let Ok(item) = indices(item, models) else { return Err(super::Untranslatable { path }) };
                subagents.push(item).expect("same capacity");
            }
            Some(subagents.into_boxed())
        }
        None => None,
    };
    Ok(p::LlmLater { main, subagents })
}

fn indices(value: &w::ModelEffort, models: &[Model]) -> Result<p::ModelEffort, w::LlmWhy> {
    let mut found = None;
    for (at, model) in models.iter().enumerate() {
        if !model.name.is_empty() && *model.name == *value.model.as_ref() {
            found = Some((at, model));
            break;
        }
    }
    let Some((at, model)) = found else {
        return Err(w::LlmWhy::Unconfigured);
    };
    let effort = match &value.effort {
        Some(name) => {
            let mut effort = None;
            for (index, item) in model.efforts.iter().enumerate() {
                if **item == **name {
                    effort = Some(u8::try_from(index).expect("checked efforts"));
                    break;
                }
            }
            if effort.is_none() {
                return Err(w::LlmWhy::Effort);
            }
            effort
        }
        None => None,
    };
    let speed = match &value.speed {
        Some(name) => Some(skein_lib::Name::from_checked(name).ok_or(w::LlmWhy::Speed)?),
        None => None,
    };
    Ok(p::ModelEffort { model: u8::try_from(at).expect("checked models"), effort, speed })
}

/// A model the core refused, by its configured name; an index past configuration is a problem,
/// as the core names only configured ones.
pub(crate) fn refusal(model: u8, why: p::LlmWhy, models: &[Model]) -> Result<w::Refusal, w::Problem> {
    let Some(model) = models.get(usize::from(model)) else {
        return Err(w::Problem { path: w::paths::REFUSAL_LLM_MODEL, reason: skein_codec::Reason::Bound });
    };
    if model.name.is_empty() {
        return Err(w::Problem { path: w::paths::REFUSAL_LLM_MODEL, reason: skein_codec::Reason::Bound });
    }
    let why = match why {
        p::LlmWhy::Unconfigured => w::LlmWhy::Unconfigured,
        p::LlmWhy::Effort => w::LlmWhy::Effort,
        p::LlmWhy::Speed => w::LlmWhy::Speed,
        p::LlmWhy::Charter => w::LlmWhy::Charter,
        p::LlmWhy::Authority => w::LlmWhy::Authority,
        p::LlmWhy::Procedure => w::LlmWhy::Procedure,
        p::LlmWhy::Repeated => w::LlmWhy::Repeated,
    };
    Ok(w::Refusal::Llm(w::RefusalLlm { model: bytes::copy_of(&model.name), why }))
}

fn settings_items(bytes: &[u8], models: &[Model], limits: &w::Limits) -> Result<Option<Lacking>, w::Problem> {
    let mut reader = Reader::new(bytes);
    for _ in 0..t::SETTINGS_ITEMS {
        let Some(bytes) = piece(&mut reader)? else {
            return Ok(None);
        };
        let mut row = Reader::new(&bytes);
        let item = w::SettingItem::decode(limits, &mut row)?;
        if !row.is_empty() {
            return Err(super::problem(skein_codec::Reason::Malformed));
        }
        let found = match &item.edit {
            w::SettingEdit::Removed | w::SettingEdit::Reset => None,
            w::SettingEdit::Set(value) => match &value.value {
                w::SettingValue::Template(value) => lacking(value.llm.as_ref(), models),
                w::SettingValue::Charter(value) => {
                    let mut found = settings_model(&value.model, models);
                    for alternative in &value.alternatives {
                        if found.is_none() {
                            found = settings_model(alternative, models);
                        }
                    }
                    found
                }
                w::SettingValue::Overlay(value) => {
                    let mut found = None;
                    if let Some(model) = &value.model {
                        found = settings_model(model, models);
                    }
                    if let Some(alternatives) = &value.alternatives {
                        for model in alternatives {
                            if found.is_none() {
                                found = settings_model(model, models);
                            }
                        }
                    }
                    found
                }
                w::SettingValue::Policy(value) => {
                    let mut found = settings_selector(value.ceiling.models.as_ref(), models);
                    for role in &value.roles {
                        if found.is_none() {
                            found = settings_selector(role.authority.models.as_ref(), models);
                        }
                    }
                    found
                }
                w::SettingValue::Model(_)
                | w::SettingValue::Provider(_)
                | w::SettingValue::Worker(_)
                | w::SettingValue::Application(_)
                | w::SettingValue::Limits(_) => None,
                w::SettingValue::Rules(value) => settings_selector(value.ceiling.models.as_ref(), models),
            },
        };
        if found.is_some() {
            return Ok(found);
        }
    }
    if !reader.is_empty() {
        return Err(super::problem(skein_codec::Reason::Bound));
    }
    Ok(None)
}
fn settings_selector(selector: Option<&w::ModelSet>, models: &[Model]) -> Option<Lacking> {
    match selector {
        Some(w::ModelSet::Names(names)) => {
            for name in &names.names {
                let mut configured = false;
                for model in models {
                    configured |= model.name.as_ref() == name.as_ref();
                }
                if !configured {
                    return Some(Lacking { model: name.clone(), why: w::LlmWhy::Unconfigured });
                }
            }
        }
        Some(w::ModelSet::All) | None => {}
    }
    None
}
fn settings_model(model: &w::SettingModel, models: &[Model]) -> Option<Lacking> {
    for configured in models {
        if configured.name.as_ref() == model.name.as_ref() {
            if let Some(effort) = &model.effort {
                let mut offered = false;
                for name in &configured.efforts {
                    offered |= name.as_ref() == effort.as_ref();
                }
                if !offered {
                    return Some(Lacking { model: bytes::copy_of(model.name.as_ref()), why: w::LlmWhy::Effort });
                }
            }
            return None;
        }
    }
    Some(Lacking { model: bytes::copy_of(model.name.as_ref()), why: w::LlmWhy::Unconfigured })
}
