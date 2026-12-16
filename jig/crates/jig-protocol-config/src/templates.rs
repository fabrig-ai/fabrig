//! Configured defaults for client shapes of work (jig/docs/design/protocol/configuration-templates.md, 1 and 3).
use crate::{Limits, Path, Problems, What, check, read};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::people::{Symbol, TemplateBudget, TemplateDeadline, TemplateExecutor};
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{Charter, Model, Template};
use skein_json::{Document, document::Kind};
use skein_lib::{Duration, List};

pub(crate) fn templates(
    document: &Document,
    at: u32,
    path: &Path,
    charters: &[Charter],
    models: &[Model],
    limits: &Limits,
    problems: &mut Problems,
) -> Option<Box<[Template]>> {
    let items = report_list(read::list(document, at, limits.core.templates), path, problems)?;
    let mut templates = List::<Template>::with_capacity(items.len());
    for (index, at) in items.iter().enumerate() {
        let path = check::index(path, index);
        if let Some(template) = template(document, *at, &path, models, limits, problems) {
            for previous in &templates {
                if previous.number == template.number {
                    problems.push(path.member(b"number"), What::Unique);
                    break;
                }
            }
            match template.executor {
                TemplateExecutor::Charter(number) => {
                    let mut configured = None;
                    for charter in charters {
                        if charter.number == number {
                            configured = Some(charter);
                        }
                    }
                    match (configured, &template.llm) {
                        (None, _) => problems.push(path.member(b"executor"), What::Refers),
                        (Some(charter), Some(choice)) => {
                            charters_models(charter, choice, models, &path.member(b"llm"), problems);
                        }
                        (Some(_), None) => {}
                    }
                }
                TemplateExecutor::Chosen => {}
            }
            templates.push(template).expect("bounded templates");
        }
    }
    let templates = templates.into_boxed();
    Some(templates)
}

/// Validate the retained choice after applying each project's executor override.
pub(crate) fn check_overrides(
    engine: &crate::Engine,
    overrides: &[jig_domain_core_vocabulary::people::TemplateOverride],
    path: &Path,
    problems: &mut Problems,
) {
    for (index, entry) in overrides.iter().enumerate() {
        let path = check::index(path, index);
        let mut known = false;
        for template in &engine.templates {
            if template.number == entry.template {
                known = true;
                let executor = entry.executor.unwrap_or(template.executor);
                if !jig_domain_core_vocabulary::settings::templates::valid_executor(
                    template,
                    executor,
                    &engine.charters,
                    &engine.llm.models(),
                ) {
                    problems.push(path.member(b"executor"), What::Refers);
                }
            }
        }
        if !known {
            problems.push(path.member(b"template"), What::Refers);
        }
    }
}

fn report(value: Result<u64, What>, path: &Path, problems: &mut Problems) -> Option<u64> {
    match value {
        Ok(value) => Some(value),
        Err(what) => {
            problems.push(path.clone(), what);
            None
        }
    }
}
fn report_list(value: Result<List<u32>, What>, path: &Path, problems: &mut Problems) -> Option<List<u32>> {
    match value {
        Ok(value) => Some(value),
        Err(what) => {
            problems.push(path.clone(), what);
            None
        }
    }
}
fn template(
    document: &Document,
    at: u32,
    path: &Path,
    models: &[Model],
    limits: &Limits,
    problems: &mut Problems,
) -> Option<Template> {
    let mut object = check::object(document, at, path, problems, "template")?;
    let number = check::count(&mut object, document, b"number", path, problems);
    let (member, text, name) = if let Some(at) = object.member(document, b"shown") {
        (b"shown".as_slice(), Some(at), check::setting_name(&mut object, document, path, problems))
    } else {
        (b"name".as_slice(), object.member(document, b"name"), None)
    };
    let shown = shown(document, path, limits.core.documents.text_bytes, member, text, problems);
    let executor = match object.required(document, b"executor", path, problems) {
        Some(at) => executor(document, at, &path.member(b"executor"), problems),
        None => None,
    };
    let contract = match object.required(document, b"contract", path, problems) {
        Some(at) => contract(document, at, &path.member(b"contract"), &limits.core.tasks, problems),
        None => None,
    };
    let shallower = check::count(&mut object, document, b"shallower", path, problems);
    let budget = match object.required(document, b"budget", path, problems) {
        Some(at) => budget(document, at, &path.member(b"budget"), problems),
        None => None,
    };
    let deadline = match object.required(document, b"deadline", path, problems) {
        Some(at) => deadline(document, at, &path.member(b"deadline"), problems),
        None => None,
    };
    let tracked = match object.required(document, b"tracked", path, problems) {
        Some(at) => priority(document, at, &path.member(b"tracked"), problems),
        None => Err(What::Missing),
    };
    let conversation = check::boolean(&mut object, document, b"conversation", path, problems);
    let listed = check::boolean(&mut object, document, b"listed", path, problems);
    let ended_by = match object.member(document, b"ended_by") {
        None => tasks::EndedBy::Result,
        Some(at) if named(document, at, b"result") => tasks::EndedBy::Result,
        Some(at) if named(document, at, b"requester") => tasks::EndedBy::Requester,
        Some(at) if named(document, at, b"standing") => tasks::EndedBy::Standing,
        Some(at) => match closer(document, at, &path.member(b"ended_by")) {
            Ok(value) => tasks::EndedBy::Closer(value),
            Err(what) => {
                problems.push(path.member(b"ended_by"), what);
                return None;
            }
        },
    };
    let retention = check::text(&mut object, document, b"retention", path, problems);
    let label = check::count(&mut object, document, b"label", path, problems);
    let grace = match object.required(document, b"grace_ms", path, problems) {
        Some(at) => grace(document, at, &path.member(b"grace_ms"), problems),
        None => Err(What::Missing),
    };
    let llm = match object.required(document, b"llm", path, problems) {
        Some(at) => choice(document, at, &path.member(b"llm"), models, problems),
        None => Err(What::Missing),
    };
    let cadence = match object.member(document, b"cadence") {
        Some(at) => crate::forms::read_cadence(document, at, &path.member(b"cadence"), problems),
        None => None,
    };
    let resources: Option<Box<[Symbol]>> = match object.member(document, b"resources") {
        Some(at) => resources(document, at, &path.member(b"resources"), limits.core.tasks.holdings, problems),
        None => Some(Box::new([])),
    };
    object.finish(document, path, problems);
    let retention = match retention?.as_ref() {
        b"kept" => tasks::Retention::Kept,
        b"forgotten_once_read" => tasks::Retention::ForgottenOnceRead,
        _ => {
            problems.push(path.member(b"retention"), What::Form);
            return None;
        }
    };
    let template = Template {
        name,
        resources: resources?,
        number: number?,
        shown: shown?,
        executor: executor?,
        contract: contract?,
        shallower: shallower?,
        budget: budget?,
        deadline: deadline?,
        tracked: tracked.ok()?,
        flags: tasks::Flags { ended_by, conversation: conversation?, listed: listed?, retention },
        label: label?,
        grace: grace.ok()?,
        llm: llm.ok()?,
        cadence,
    };
    check_template(&template, path, limits, problems);
    Some(template)
}

fn check_template(template: &Template, path: &Path, limits: &Limits, problems: &mut Problems) {
    if !tasks::shaped(
        template.flags,
        jig_domain_core_vocabulary::settings::templates::shape_executor(template.flags, template.executor),
    ) || (template.flags.ended_by == tasks::EndedBy::Standing && template.tracked.is_some())
    {
        problems.push(path.member(b"ended_by"), What::Form);
    }
    if !jig_domain_core_vocabulary::settings::templates::valid_cadence(template) {
        problems.push(path.member(b"cadence"), What::Cadence { template: template.number });
    }
    if template.number == 0 {
        problems.push(path.member(b"number"), What::Bound);
    }
    if let Some(grace) = template.grace
        && grace > limits.core.tasks.grace
    {
        problems.push(path.member(b"grace_ms"), What::Grace { template: template.number });
    }
}

fn shown(
    document: &Document,
    path: &Path,
    max: u32,
    member: &[u8],
    at: Option<u32>,
    problems: &mut Problems,
) -> Option<Box<[u8]>> {
    let Some(at) = at else {
        problems.push(path.member(b"shown"), What::Missing);
        return None;
    };
    match read::text(document, at, max) {
        Ok(text) => Some(text),
        Err(what) => {
            problems.push(path.member(member), what);
            None
        }
    }
}
fn resources(document: &Document, at: u32, path: &Path, limit: u32, problems: &mut Problems) -> Option<Box<[Symbol]>> {
    let items = report_list(read::list(document, at, limit), path, problems)?;
    let mut resources = List::<Symbol>::with_capacity(items.len());
    for (index, at) in items.iter().enumerate() {
        let path = check::index(path, index);
        let resource = match resource(document, *at, &path) {
            Ok(resource) => resource,
            Err(what) => {
                problems.push(path, what);
                return None;
            }
        };
        for previous in &resources {
            if previous == &resource {
                problems.push(path.clone(), What::Unique);
                break;
            }
        }
        resources.push(resource).expect("bounded resources");
    }
    Some(resources.into_boxed())
}
fn resource(document: &Document, at: u32, path: &Path) -> Result<Symbol, What> {
    let mut object = read::Object::shaped(document, at, "resource").or(Err(What::Form))?;
    let mut form = Problems::empty();
    let connector = check::integer(&mut object, document, b"connector", path, &mut form);
    let symbol = check::integer(&mut object, document, b"symbol", path, &mut form);
    object.finish(document, path, &mut form);
    if !form.is_empty() {
        return Err(What::Form);
    }
    let connector = u16::try_from(connector.ok_or(What::Form)?).or(Err(What::Form))?;
    let symbol = u16::try_from(symbol.ok_or(What::Form)?).or(Err(What::Form))?;
    Ok(Symbol { connector, symbol })
}
fn closer(document: &Document, at: u32, path: &Path) -> Result<tasks::Closer, What> {
    let mut object = read::Object::shaped(document, at, "ended_by").or(Err(What::Form))?;
    let mut form = Problems::empty();
    let at = object.required(document, b"closer", path, &mut form).ok_or(What::Form)?;
    object.finish(document, path, &mut form);
    let mut object = read::Object::shaped(document, at, "closer").or(Err(What::Form))?;
    let connector = check::short(&mut object, document, b"connector", path, &mut form);
    let code = check::count(&mut object, document, b"code", path, &mut form);
    object.finish(document, path, &mut form);
    if !form.is_empty() {
        return Err(What::Form);
    }
    Ok(tasks::Closer { connector: connector.ok_or(What::Form)?, code: code.ok_or(What::Form)? })
}

fn null(document: &Document, at: u32) -> bool {
    match document.token(at) {
        Some(token) => token.kind == Kind::Null,
        None => false,
    }
}
fn named(document: &Document, at: u32, name: &[u8]) -> bool {
    match read::text(document, at, 32) {
        Ok(text) => text.as_ref() == name,
        Err(_) => false,
    }
}
fn form_object(
    document: &Document,
    at: u32,
    path: &Path,
    problems: &mut Problems,
    shape: &'static str,
) -> Option<read::Object> {
    if let Some(token) = document.token(at)
        && token.kind == Kind::String
    {
        problems.push(path.clone(), What::Form);
        return None;
    }
    check::object(document, at, path, problems, shape)
}
pub(crate) fn executor(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<TemplateExecutor> {
    if named(document, at, b"chosen") {
        return Some(TemplateExecutor::Chosen);
    }
    let mut object = form_object(document, at, path, problems, "executor")?;
    let number = if object.member(document, b"charter").is_some() {
        check::count(&mut object, document, b"charter", path, problems)
    } else {
        problems.push(path.clone(), What::Form);
        None
    };
    object.finish(document, path, problems);
    Some(TemplateExecutor::Charter(number?))
}
pub(crate) fn budget(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<TemplateBudget> {
    if named(document, at, b"given") {
        return Some(TemplateBudget::Given);
    }
    let mut object = form_object(document, at, path, problems, "template-budget")?;
    let value = if let Some(at) = object.member(document, b"amount") {
        Some(TemplateBudget::Amount(report(read::integer(document, at, u64::MAX), &path.member(b"amount"), problems)?))
    } else if let Some(at) = object.member(document, b"as_allowed") {
        if null(document, at) {
            Some(TemplateBudget::AsAllowed { cap: None })
        } else {
            Some(TemplateBudget::AsAllowed {
                cap: Some(report(read::integer(document, at, u64::MAX), &path.member(b"as_allowed"), problems)?),
            })
        }
    } else {
        problems.push(path.clone(), What::Form);
        None
    };
    object.finish(document, path, problems);
    value
}
pub(crate) fn deadline(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<TemplateDeadline> {
    if named(document, at, b"given") {
        return Some(TemplateDeadline::Given);
    }
    if named(document, at, b"none") {
        return Some(TemplateDeadline::None);
    }
    let mut object = form_object(document, at, path, problems, "template-deadline")?;
    let span = if object.member(document, b"span_ms").is_some() {
        check::duration(&mut object, document, b"span_ms", path, problems)
    } else {
        problems.push(path.clone(), What::Form);
        None
    };
    object.finish(document, path, problems);
    Some(TemplateDeadline::Span(span?))
}
fn grace(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Result<Option<Duration>, What> {
    if null(document, at) {
        return Ok(None);
    }
    match read::duration(document, at) {
        Ok(span) => Ok(Some(span)),
        Err(what) => {
            problems.push(path.clone(), what);
            Err(what)
        }
    }
}
fn priority(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Result<Option<u32>, What> {
    if null(document, at) {
        return Ok(None);
    }
    let mut object = check::object(document, at, path, problems, "tracked").ok_or(What::Kind)?;
    let value = check::count(&mut object, document, b"priority", path, problems);
    object.finish(document, path, problems);
    Ok(Some(value.ok_or(What::Bound)?))
}

/// A template's LLM choice leaves each unnamed member to its charter
/// (protocol/configuration-templates.md, 1; domain/tasks/models.md, 1).
fn choice(
    document: &Document,
    at: u32,
    path: &Path,
    models: &[Model],
    problems: &mut Problems,
) -> Result<Option<tasks::LlmChoice>, What> {
    if null(document, at) {
        return Ok(None);
    }
    let mut object = check::object(document, at, path, problems, "llm-choice").ok_or(What::Kind)?;
    let first = choice_models(&mut object, document, path, models, problems);
    let later = match object.member(document, b"later") {
        Some(at) => {
            let path = path.member(b"later");
            match check::object(document, at, &path, problems, "llm-later") {
                Some(mut object) => {
                    let later = choice_models(&mut object, document, &path, models, problems);
                    object.finish(document, &path, problems);
                    let later = later?;
                    if later.main.is_some() || later.subagents.is_some() { Some(later) } else { None }
                }
                None => return Err(What::Kind),
            }
        }
        None => None,
    };
    object.finish(document, path, problems);
    let first = first?;
    if first.main.is_none() && first.subagents.is_none() && later.is_none() {
        return Ok(None);
    }
    Ok(Some(tasks::LlmChoice { account: None, main: first.main, subagents: first.subagents, later }))
}

/// Both choices name and resolve their models alike (protocol/configuration-templates.md, 1).
fn choice_models(
    object: &mut read::Object,
    document: &Document,
    path: &Path,
    models: &[Model],
    problems: &mut Problems,
) -> Result<tasks::LlmLater, What> {
    let main = match object.member(document, b"main") {
        Some(at) => match model_effort(document, at, &path.member(b"main"), models, problems) {
            Some(main) => Ok(Some(main)),
            None => Err(What::Refers),
        },
        None => Ok(None),
    };
    let Some(at) = object.member(document, b"sub_agents") else {
        return Ok(tasks::LlmLater { main: main?, subagents: None });
    };
    let path = path.member(b"sub_agents");
    let items = report_list(read::list(document, at, tasks::MODELS), &path, problems).ok_or(What::Kind)?;
    let mut subagents = List::<tasks::ModelEffort>::with_capacity(items.len());
    let mut whole = true;
    for (index, at) in items.iter().enumerate() {
        let path = check::index(&path, index);
        let Some(chosen) = model_effort(document, *at, &path, models, problems) else {
            whole = false;
            continue;
        };
        let mut repeated = false;
        for earlier in &subagents {
            repeated |= earlier.model == chosen.model;
        }
        if repeated {
            problems.push(path.member(b"model"), What::Unique);
            whole = false;
        } else {
            subagents.push(chosen).expect("sub-agents bounded by the list");
        }
    }
    if !whole {
        return Err(What::Refers);
    }
    Ok(tasks::LlmLater { main: main?, subagents: Some(subagents.into_boxed()) })
}
/// One model a template's choice names, with its effort and optional speed
/// (jig/docs/design/protocol/configuration-templates.md, 1).
fn model_effort(
    document: &Document,
    at: u32,
    path: &Path,
    models: &[Model],
    problems: &mut Problems,
) -> Option<tasks::ModelEffort> {
    let mut object = check::object(document, at, path, problems, "model-effort")?;
    let name = check::text(&mut object, document, b"model", path, problems);
    let effort = match object.required(document, b"effort", path, problems) {
        Some(at) if null(document, at) => Some(None),
        Some(at) => match read::text(document, at, jig_domain_core_vocabulary::EFFORT_BYTES) {
            Ok(effort) => Some(Some(effort)),
            Err(what) => {
                problems.push(path.member(b"effort"), what);
                None
            }
        },
        None => None,
    };
    let speed = object.member(document, b"speed");
    object.finish(document, path, problems);
    let name = name?;
    let mut configured = None;
    for (index, model) in models.iter().enumerate() {
        if model.name == name {
            configured = Some((index, model));
            break;
        }
    }
    let Some((index, model)) = configured else {
        problems.push(path.member(b"model"), What::Refers);
        return None;
    };
    let effort = match effort? {
        Some(effort) => {
            let mut taken = None;
            for (at, declared) in model.efforts.iter().enumerate() {
                if *declared == effort {
                    taken = Some(at);
                    break;
                }
            }
            match taken {
                Some(at) => Some(u8::try_from(at).expect("efforts bounded by `EFFORTS`")),
                None => {
                    problems.push(path.member(b"effort"), What::Refers);
                    return None;
                }
            }
        }
        None if model.efforts.is_empty() => None,
        None => {
            problems.push(path.member(b"effort"), What::Refers);
            return None;
        }
    };
    let speed = match speed {
        Some(at) => Some(model_speed(document, at, &path.member(b"speed"), model, problems)?),
        None => None,
    };
    Some(tasks::ModelEffort { model: u8::try_from(index).expect("models bounded by `MODELS`"), effort, speed })
}

fn model_speed(
    document: &Document,
    at: u32,
    path: &Path,
    model: &Model,
    problems: &mut Problems,
) -> Option<skein_lib::Name<32>> {
    use jig_domain_core_vocabulary::settings::catalogue::SPEED_NAME_BYTES;
    let name = match read::text(document, at, SPEED_NAME_BYTES) {
        Ok(name) => name,
        Err(what) => {
            problems.push(path.clone(), what);
            return None;
        }
    };
    if !model.takes_speed(Some(&name)) {
        problems.push(path.clone(), What::Refers);
        return None;
    }
    skein_lib::Name::from_checked(&name)
}
/// Refuse each model a template's choice names that its charter does not: its main model or one
/// of its alternatives (protocol/configuration-engine.md, 1, and protocol/configuration-templates.md, 1).
fn charters_models(
    charter: &Charter,
    choice: &tasks::LlmChoice,
    models: &[Model],
    path: &Path,
    problems: &mut Problems,
) {
    if let Some(main) = choice.main
        && !among(charter, models, main)
    {
        problems.push(path.member(b"main").member(b"model"), What::Refers);
    }
    for (index, chosen) in choice.subagents.as_deref().unwrap_or_default().iter().enumerate() {
        if !among(charter, models, *chosen) {
            problems.push(check::index(&path.member(b"sub_agents"), index).member(b"model"), What::Refers);
        }
    }
}
fn among(charter: &Charter, models: &[Model], chosen: tasks::ModelEffort) -> bool {
    let Some(model) = models.get(usize::from(chosen.model)) else {
        return false;
    };
    let mut listed = charter.policy.model.name == model.name;
    for alternative in &charter.policy.alternatives {
        listed |= alternative.name == model.name;
    }
    listed
}

fn contract(
    document: &Document,
    at: u32,
    path: &Path,
    limits: &tasks::Limits,
    problems: &mut Problems,
) -> Option<tasks::Contract> {
    let mut object = check::object(document, at, path, problems, "contract")?;
    let value = if let Some(at) = object.member(document, b"report") {
        let path = path.member(b"report");
        let mut report = check::object(document, at, &path, problems, "report")?;
        let words = check::count(&mut report, document, b"words", &path, problems);
        report.finish(document, &path, problems);
        Some(tasks::Contract::Report { words: words? })
    } else if let Some(at) = object.member(document, b"change") {
        change(document, at, &path.member(b"change"), problems)
    } else if let Some(at) = object.member(document, b"verdict") {
        verdict(document, at, &path.member(b"verdict"), limits, problems)
    } else {
        problems.push(path.clone(), What::Form);
        return None;
    };
    object.finish(document, path, problems);
    let value = value?;
    if !tasks::valid_contract(limits, &value) {
        problems.push(path.clone(), What::Bound);
    }
    Some(value)
}
fn change(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<tasks::Contract> {
    let mut object = check::object(document, at, path, problems, "change")?;
    let connector = check::short(&mut object, document, b"connector", path, problems);
    let kind = check::short(&mut object, document, b"kind", path, problems);
    let words = check::count(&mut object, document, b"words", path, problems);
    object.finish(document, path, problems);
    Some(tasks::Contract::Change { connector: connector?, kind: kind?, words: words?, choices: Box::new([]) })
}
fn verdict(
    document: &Document,
    at: u32,
    path: &Path,
    limits: &tasks::Limits,
    problems: &mut Problems,
) -> Option<tasks::Contract> {
    let mut object = check::object(document, at, path, problems, "verdict")?;
    let items = check::list(&mut object, document, b"choices", limits.contract_choices, path, problems);
    object.finish(document, path, problems);
    let items = items?;
    let mut choices = List::with_capacity(items.len());
    for (index, at) in items.iter().enumerate() {
        let path = check::index(&path.member(b"choices"), index);
        let mut object = check::object(document, *at, &path, problems, "verdict-choice")?;
        let code = check::count(&mut object, document, b"code", &path, problems);
        let words = check::count(&mut object, document, b"words", &path, problems);
        let followups = check::count(&mut object, document, b"followups", &path, problems);
        let fields = match object.required(document, b"fields", &path, problems) {
            Some(at) => fields(document, at, &path.member(b"fields"), problems),
            None => None,
        };
        object.finish(document, &path, problems);
        choices
            .push(tasks::Verdict { code: code?, words: words?, followups: followups?, fields: fields? })
            .expect("bounded choices");
    }
    Some(tasks::Contract::Verdict { choices: choices.into_boxed() })
}
fn fields(document: &Document, at: u32, path: &Path, problems: &mut Problems) -> Option<Box<[tasks::FieldRule]>> {
    let items = report_list(read::list(document, at, document.len()), path, problems)?;
    let mut fields = List::with_capacity(items.len());
    for (index, at) in items.iter().enumerate() {
        let path = check::index(path, index);
        let mut object = check::object(document, *at, &path, problems, "verdict-field")?;
        let name = check::text(&mut object, document, b"name", &path, problems);
        let max = check::count(&mut object, document, b"max", &path, problems);
        object.finish(document, &path, problems);
        fields.push(tasks::FieldRule { name: name?, max: max? }).expect("bounded fields");
    }
    Some(fields.into_boxed())
}

pub(crate) fn overrides(
    document: &Document,
    at: u32,
    path: &Path,
    limit: u32,
    problems: &mut Problems,
) -> Option<Box<[jig_domain_core_vocabulary::people::TemplateOverride]>> {
    let items = report_list(read::list(document, at, limit), path, problems)?;
    let mut entries = List::<jig_domain_core_vocabulary::people::TemplateOverride>::with_capacity(items.len());
    for (index, at) in items.iter().enumerate() {
        let path = check::index(path, index);
        let mut object = check::object(document, *at, &path, problems, "template-override")?;
        let template = check::count(&mut object, document, b"template", &path, problems);
        if let Some(number) = template {
            for previous in &entries {
                if previous.template == number {
                    problems.push(path.member(b"template"), What::Unique);
                    break;
                }
            }
        }
        let at = object.required(document, b"executor", &path, problems)?;
        let executor =
            if null(document, at) { None } else { Some(executor(document, at, &path.member(b"executor"), problems)?) };
        let at = object.required(document, b"budget", &path, problems)?;
        let budget =
            if null(document, at) { None } else { Some(budget(document, at, &path.member(b"budget"), problems)?) };
        let at = object.required(document, b"deadline", &path, problems)?;
        let deadline =
            if null(document, at) { None } else { Some(deadline(document, at, &path.member(b"deadline"), problems)?) };
        let priority = check::optional(&mut object, document, b"priority", &path, problems).ok()?;
        let priority = match priority {
            Some(value) => match u32::try_from(value) {
                Ok(value) => Some(value),
                Err(_) => {
                    problems.push(path.member(b"priority"), What::Bound);
                    return None;
                }
            },
            None => None,
        };
        object.finish(document, &path, problems);
        entries
            .push(jig_domain_core_vocabulary::people::TemplateOverride {
                template: template?,
                executor,
                budget,
                deadline,
                priority,
            })
            .expect("bounded overrides");
    }
    Some(entries.into_boxed())
}
