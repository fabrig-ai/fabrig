//! A change's branch, authority and model terms recorded by a held work recipe.
use crate::change::{self, ChangeRefused};
use alloc::boxed::Box;
use jig_domain_contract::procedures::Delegate;
use jig_domain_core_vocabulary::{Model, tasks};
use skein_lib::{Env, List};
use temper_engine_domain_boundary::{ChangeCall, ChangeLlm};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;
use temper_engine_domain_settings::work::WorkSettings;
use temper_engine_domain_translate::change_llm;
use temper_engine_domain_ways::work::models::filter_change_choice;
use temper_protocol_temper_dir as dir;
const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);
const LANDING: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
const MINE: &[u8] = b"branch mine: in a way the goal's closer lands its held branch whole";
#[derive(Debug)]
pub struct Binding<'a> {
    pub project: u32,
    pub way: &'a [u8],
    pub revision: u64,
}

#[derive(Debug)]
pub struct Setup<'a> {
    pub task: u64,
    pub context: &'a tasks::DelegationContext,
    pub change: &'a ChangeCall,
    pub repository: &'a forge::Repository,
    pub base: Box<[u8]>,
    pub text: Option<Box<[u8]>>,
    pub llm: ChangeLlm,
    pub direct: bool,
}

pub fn prepare(
    forge: &forge::Domain,
    connector: u16,
    env: &Env<Limits>,
    member: &mut Delegate,
    setup: Setup<'_>,
) -> Result<(), ChangeRefused> {
    let Setup { task, context, change, repository, base, text, llm, direct } = setup;
    if change.branch.is_some() {
        return Err(ChangeRefused::Words(MINE.into()));
    }
    if let Some(landing) = &change.landing
        && change::change_landing(forge, env, task, repository, Some(landing))? != base
    {
        return Err(ChangeRefused::Words(LANDING.into()));
    }
    if change.merge.is_some()
        && !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND))
    {
        return Err(ChangeRefused::Words(
            b"change's merge: its authority does not delegate to the merge job.".as_slice().into(),
        ));
    }
    change::change_repairs(forge, env, change, repository, &base)?;
    let authority = &mut member.authority;
    authority.grants = match change::change_grants(connector, env, repository, &authority.grants, false, false) {
        Ok(grants) => grants,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    authority.delegation.tasks =
        authority.delegation.tasks.min(change::change_task_limit(env)).min(context.tasks_left.saturating_sub(1));
    authority.delegation.depth = authority.delegation.depth.min(2);
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    let mut parameters = List::with_capacity(env.limits.tasks.parameters);
    temper_engine_domain_ways::work::change::rebase_parameters(
        core::mem::replace(&mut member.spec.parameters, Box::new([])),
        &mut parameters,
        &base,
        text.as_ref(),
    )
    .or(Err(BAD_CHANGE))?;
    if llm != ChangeLlm::default() {
        parameters
            .push(tasks::Parameter::Bytes { name: 11, value: change_llm::spell(None, &llm) })
            .or(Err(BAD_CHANGE))?;
    }
    if let Err(why) = change::add_change_options(&mut parameters, change) {
        return Err(ChangeRefused::Refusal(why));
    }
    member.spec.parameters = parameters.into_boxed();
    if let tasks::Contract::Change { kind, .. } = &mut member.contract {
        let way = temper_engine_domain_ways::work::change::change_text(&member.spec.parameters, forge::WAY_CHANGE);
        *kind = if direct {
            temper_engine_domain_translate::change_plan::change_result_kind(forge, repository, &base, way)
        } else {
            1
        };
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "the change keeps its caller and recipe values with the selected charter facts"
)]
pub fn tool_values(
    forge: &forge::Domain,
    kept: &WorkSettings,
    models: &[Model],
    binding: Binding<'_>,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    recipe: &mut dir::WayChange,
    ignored: &mut List<Box<[u8]>>,
) -> Result<ChangeLlm, ChangeRefused> {
    if let Some(number) = change.producer {
        let Some(charter) = kept.offered(number) else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        let Some(name) = charter.name() else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Charter(number)) {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        recipe.producer = Some(dir::GateCharter { name: name.into(), scope: dir::CharterScope::Deployment });
    }
    let mut llm = change.llm.clone();
    let charters = forge.charters();
    let producing = if llm.producer.is_some() {
        producer(forge, kept, binding, recipe.producer.as_ref())?
    } else {
        charters.change
    };
    model_hints(kept, models, (producing, charters.review), context.authority.models, &mut llm, ignored);
    Ok(llm)
}

/// The two optional choices name models the selected charters and caller allow.
pub fn model_hints(
    kept: &WorkSettings,
    models: &[Model],
    (producer, review): (u32, u32),
    allowed: tasks::Models,
    llm: &mut ChangeLlm,
    ignored: &mut List<Box<[u8]>>,
) {
    for (number, role, choice) in
        [(producer, b"producer".as_slice(), &mut llm.producer), (review, b"review", &mut llm.review)]
    {
        filter_change_choice(kept.offered(number), models, allowed, role, choice, ignored);
    }
}

#[expect(clippy::manual_map, reason = "step code matches composed charter settings without closures")]
fn producer(
    forge: &forge::Domain,
    kept: &WorkSettings,
    binding: Binding<'_>,
    producer: Option<&dir::GateCharter>,
) -> Result<u32, ChangeRefused> {
    let Some(choice) = producer else { return Ok(forge.charters().change) };
    let reference = match choice.scope {
        dir::CharterScope::Deployment => {
            return kept.offered_named(&choice.name).ok_or(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        dir::CharterScope::Project => tasks::CharterRef::Project(choice.name.clone()),
        dir::CharterScope::Composed => {
            tasks::CharterRef::Composed { way: binding.way.into(), recipe: choice.name.clone() }
        }
    };
    let refused = ChangeRefused::Refusal(tasks::Refusal::Executor);
    let Some(set) = kept.set(binding.project, binding.revision) else { return Err(refused) };
    let settings = match reference {
        tasks::CharterRef::Project(name) => {
            let mut found = None;
            for charter in &set.charters {
                if charter.name == name {
                    found = Some(charter.settings.as_ref());
                    break;
                }
            }
            found
        }
        tasks::CharterRef::Composed { way, recipe } => match set.composed_named(&way, &recipe) {
            Some(charter) => Some(charter.settings.as_ref()),
            None => None,
        },
    };
    let Some(settings) = settings else { return Err(refused) };
    kept.offered_named(settings).ok_or(refused)
}
