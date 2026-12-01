//! Change tool creations take their recipe and branch destination from the work's record
//! (temper/docs/design/domain/ways/README.md, 3 and 6).
use super::{ChangePlan, ChangeRefused, Domain, Env, Limits, forge, tasks};
use crate::route::{Decision, Delegate, work};
use crate::{ChangeCall, ChangeLlm, StartWork, WorkCommand};
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_procedures::recipe_terms::{self, Binding, Setup};
use temper_protocol_temper_dir as dir;

const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);

pub(super) fn member(
    domain: &Domain,
    env: &Env<Limits>,
    run: &tasks::RunContext,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    spend: u64,
    ignored: &mut List<Box<[u8]>>,
) -> Result<Delegate, ChangeRefused> {
    let task = run.task;
    let repository = repository(domain, context.project, change)?;
    let mut call = creation(&repository, change);
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values =
        work::Making { call: &call, requester: work::Requester::Task(task), offer: None, caller: Some(context) };
    let mut member = match work::make(domain, env.wall, run, change.recipe.as_deref(), values) {
        Ok(member) => member.delegate,
        Err(why) => return Err(work::tool::refused(why)),
    };
    let mut recipe = read(&member)?;
    let work = run.recipes.as_ref().expect("a member has a work binding");
    let revision = run.work_charters.unwrap_or(work.revision);
    let binding = Binding { project: context.project, way: &work.name, revision };
    let llm = tool_values(domain, binding, context, change, &mut recipe, ignored)?;
    let text = if change.producer.is_some() || change.questions.is_some() {
        Some(dir::write_change(&recipe))
    } else {
        None // Keep the recipe parameter byte for byte.
    };
    let base = destination(domain, env, Some(task), &repository, recipe.into)?;
    let setup = Setup { task, context, change, repository: &repository, base, text, llm };
    prepare(domain, env, &mut member, setup)?;
    Ok(member)
}

pub(in crate::route) fn standing(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    caller: &jig_domain_contract::requests::Caller,
    changes: &[ChangeCall],
) -> Result<ChangePlan, ChangeRefused> {
    let task = caller.context.task;
    let context = &caller.delegation;
    let mut grant = None;
    let mut read_grant = false;
    for change in changes {
        if work::tool::starts_way(domain, context.project, &change.work) {
            if !read_grant {
                grant = work::tool::grant(&caller.context)?;
                read_grant = true;
            }
            work::tool::check_grant(grant.as_ref(), &change.work, change.recipe.is_some(), Some(change))?;
        } else if change.recipe.is_some() {
            return Err(work::tool::ask_person(&[b"recipe: a standing role has no work with a way; use way"]));
        }
    }
    temper_engine_domain_procedures::change::change_plan_authority(Some(&caller.context), context, changes)?;
    let Ok(count) = u32::try_from(changes.len()) else { return Err(ChangeRefused::Refusal(tasks::Refusal::Batch)) };
    if count == 0 {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    }
    let rooms = temper_engine_domain_procedures::change::change_task_rooms(env, context, count)?;
    let spend = temper_engine_domain_procedures::change::change_batch_spend(context, count)?;
    let mut batch = List::with_capacity(count);
    let mut ignored = List::with_capacity(count.saturating_mul(2));
    for (index, change) in changes.iter().enumerate() {
        let mut context = context.clone();
        if count > 1 {
            context.tasks_left = rooms.get(index).expect("one share per change").saturating_add(1);
        }
        let mut member = if work::tool::starts_way(domain, context.project, &change.work) {
            let repository = repository(domain, context.project, change)?;
            let mut call = creation(&repository, change);
            work::tool::apply(&mut call, &change.work);
            let mut member = work::tool::start(domain, env, decision, caller, call, spend, grant.as_ref())?;
            let mut recipe = read(&member)?;
            let work = member.recipes.as_ref().expect("a way start has recipes");
            let binding = Binding { project: context.project, way: &work.name, revision: work.revision };
            let llm = tool_values(domain, binding, &context, change, &mut recipe, &mut ignored)?;
            let text = if change.producer.is_some() || change.questions.is_some() {
                Some(dir::write_change(&recipe))
            } else {
                None
            };
            let base = destination(domain, env, None, &repository, recipe.into)?;
            let setup = Setup { task, context: &context, change, repository: &repository, base, text, llm };
            prepare(domain, env, &mut member, setup)?;
            member
        } else {
            super::change_member(domain, env, (task, &context), change, batch.as_slice(), spend, &mut ignored)?
        };
        let earlier = changes.get(..index).expect("earlier changes in the same call");
        member.dependencies = temper_engine_domain_procedures::change::change_dependencies(change, earlier)?;
        batch.push(member).expect("one creation per change");
    }
    Ok(ChangePlan { batch: batch.into_boxed(), ignored: ignored.into_boxed() })
}

fn repository(domain: &Domain, project: u32, change: &ChangeCall) -> Result<forge::Repository, ChangeRefused> {
    let repository = match temper_engine_domain_procedures::change::change_repository(
        &domain.forge,
        project,
        change.repository.as_deref(),
    ) {
        Ok(repository) => repository,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    temper_engine_domain_procedures::change::refuse_named_branch(&repository, change)?;
    Ok(repository)
}

fn creation(repository: &forge::Repository, change: &ChangeCall) -> StartWork {
    let mut call = work::tool::creation(repository.project, WorkCommand::Change, change.words.clone());
    call.repository = Some(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() });
    call
}

fn read(member: &Delegate) -> Result<dir::WayChange, ChangeRefused> {
    let Some(text) = change_text(&member.spec.parameters, forge::WAY_CHANGE) else { return Err(BAD_CHANGE) };
    let Ok(recipe) = dir::read_change(text) else { return Err(BAD_CHANGE) };
    Ok(recipe)
}

use temper_engine_domain_procedures::catch_up;
pub(super) use temper_engine_domain_ways::work::change::change_text;

pub(super) fn destination(
    domain: &Domain,
    env: &Env<Limits>,
    parent: Option<u64>,
    repository: &forge::Repository,
    into: dir::Into,
) -> Result<Box<[u8]>, ChangeRefused> {
    catch_up::destination(&domain.forge, env, parent, repository, into)
}

/// A held goal branch's context comes from the resource notices, including recipe moves.
pub(super) fn branch_holder<'a>(
    domain: &'a Domain,
    env: &Env<Limits>,
    name: &forge::Name,
) -> Option<&'a tasks::RunContext> {
    let resource = forge::routing::hub_name(domain.config.forge_connector, name, &env.limits.tasks)?;
    domain.forge.resource_holder_context(&resource)
}

/// Rebind a restored goal hold only after the engine has told its standing recipe.
pub(in crate::route) fn restore_holder_base(
    domain: &mut Domain,
    env: &Env<Limits>,
    resource: &tasks::Name,
    holder: &tasks::RunContext,
) {
    if let Some(name) = forge::routing::forge_name(domain.config.forge_connector, resource, env.limits.forge.name_bytes)
        && domain.forge.is_goal_branch(&name)
        && let Some(hold) = domain.forge.hold(&name)
        && hold.task == holder.task
        && let Some(base) = goal_base(domain, env, holder, &name)
    {
        domain.forge.bind_goal_base(name, base);
    }
}

/// Supply a goal hold's non-default base to the forge, including on restore.
pub(super) fn goal_base(
    domain: &Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    name: &forge::Name,
) -> Option<forge::GoalBase> {
    if let Some(commit) = work::offered_branch(row) {
        return Some(forge::GoalBase::Offered(commit));
    }
    catch_up::goal_base(&domain.forge, env, row, name)
}

fn prepare(domain: &Domain, env: &Env<Limits>, member: &mut Delegate, setup: Setup<'_>) -> Result<(), ChangeRefused> {
    recipe_terms::prepare(&domain.forge, domain.config.forge_connector, env, member, setup)
}

fn tool_values(
    domain: &Domain,
    binding: Binding<'_>,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    recipe: &mut dir::WayChange,
    ignored: &mut List<Box<[u8]>>,
) -> Result<ChangeLlm, ChangeRefused> {
    recipe_terms::tool_values(
        &domain.forge,
        &domain.work_settings,
        &domain.models,
        binding,
        context,
        change,
        recipe,
        ignored,
    )
}

/// The two optional choices name models the selected charters and caller allow.
pub(super) fn model_hints(
    domain: &Domain,
    (producer, review): (u32, u32),
    allowed: tasks::Models,
    llm: &mut ChangeLlm,
    ignored: &mut List<Box<[u8]>>,
) {
    recipe_terms::model_hints(&domain.work_settings, &domain.models, (producer, review), allowed, llm, ignored);
}
