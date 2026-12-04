//! The root supplies the currently kept work and model facts to the member builder.
use super::{Domain, Env, Limits, Refusal, forge, tasks};
use crate::route::forge_route::OpenedInput;
use alloc::boxed::Box;
use skein_lib::{List, Wall};
use temper_engine_domain_procedures::change::ChangeRefused;
use temper_engine_domain_procedures::work_members::{self, Inputs};
pub(crate) use temper_engine_domain_procedures::work_members::{Making, Member};
pub(crate) use temper_engine_domain_ways::work::Delegates;
use temper_engine_domain_ways::{RECIPE_CHANGE, Resolved, work};

pub(in crate::route) fn inputs(domain: &Domain) -> Inputs<'_> {
    Inputs {
        forge: &domain.forge,
        settings: &domain.work_settings,
        models: &domain.models,
        connector: domain.config.forge_connector,
    }
}

pub(crate) fn make(
    domain: &Domain,
    wall: Wall,
    row: &tasks::RunContext,
    recipe: Option<&[u8]>,
    values: Making<'_>,
    executor: Delegates,
) -> Result<Member, Refusal> {
    work_members::make(inputs(domain), wall, row, recipe, values, executor)
}

pub(crate) fn gather(
    domain: &Domain,
    wall: Wall,
    row: &tasks::RunContext,
    values: Making<'_>,
) -> Result<Member, Refusal> {
    work_members::gather(inputs(domain), wall, row, values)
}

/// A diff in the selected repository, supplied by a person, a chat or a write job.
pub(in crate::route) struct HandedChange {
    pub repository: forge::Repository,
    pub input: OpenedInput,
    pub title: Option<Box<[u8]>>,
    pub holder: Option<u64>,
}

/// Fill a root from its selected, resolved recipes. The door supplies the source,
/// not a second choice of change policy, and admits the returned member as its own.
pub(in crate::route) fn resolved_root(
    domain: &Domain,
    env: &Env<Limits>,
    values: Making<'_>,
    resolved: Resolved,
    handed: Option<HandedChange>,
) -> Result<Member, Refusal> {
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolution includes its start recipe");
    let parameters = match handed {
        Some(handed) => Some(handed_parameters(domain, env, recipe, &values.call.words, handed)?),
        None => None,
    };
    let mut member = work_members::fill_with_parameters(
        inputs(domain),
        env.wall,
        values,
        None,
        &resolved.recipes,
        recipe,
        parameters,
    )?;
    member.delegate.recipes = Some(Box::new(resolved.recipes));
    Ok(member)
}

fn handed_parameters(
    domain: &Domain,
    env: &Env<Limits>,
    recipe: &tasks::Recipe,
    words: &[u8],
    HandedChange { repository, input, title, holder }: HandedChange,
) -> Result<Box<[tasks::Parameter]>, Refusal> {
    const BAD_SPEC: Refusal = Refusal::Core(super::people::Refusal::Limit { which: super::people::LimitKind::Spec });
    let text = work::change::change_text(&recipe.parameters, RECIPE_CHANGE).ok_or(BAD_SPEC)?;
    let change = temper_protocol_temper_dir::read_change(text).or(Err(BAD_SPEC))?;
    let base = match temper_engine_domain_procedures::catch_up::destination(
        &domain.forge,
        env,
        None,
        &repository,
        change.into,
    ) {
        Ok(base) => base,
        Err(ChangeRefused::Words(words)) => return Err(Refusal::Words(words)),
        Err(ChangeRefused::Refusal(_)) => return Err(BAD_SPEC),
    };
    let target = forge::routing::change_parameters(domain.config.forge_connector, repository.provider, base);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    let change = if title.is_some() {
        work::titled_change_parameters(target, title, recipe)
    } else {
        work::change_parameters(target, words, recipe)
    };
    for parameter in change {
        parameters.push(parameter).or(Err(BAD_SPEC))?;
    }
    match input {
        OpenedInput::Pushed { parameter } => {
            parameters.push(tasks::Parameter::Bytes { name: 19, value: parameter }).or(Err(BAD_SPEC))?;
            if let Some(holder) = holder {
                parameters.push(tasks::Parameter::Number { name: 20, value: holder }).or(Err(BAD_SPEC))?;
            }
        }
        OpenedInput::Written(value) => {
            parameters
                .push(tasks::Parameter::Bytes { name: forge::routing::WRITTEN_FILES, value })
                .or(Err(BAD_SPEC))?;
        }
    }
    Ok(parameters.into_boxed())
}

pub(super) fn fill(
    domain: &Domain,
    wall: Wall,
    values: Making<'_>,
    parent: Option<&tasks::RunContext>,
    recipes: &tasks::Recipes,
    recipe: &tasks::Recipe,
) -> Result<Member, Refusal> {
    work_members::fill(inputs(domain), wall, values, parent, recipes, recipe)
}
