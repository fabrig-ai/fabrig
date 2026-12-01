//! Change tool creations take their recipe and branch destination from the work's record
//! (temper/docs/design/domain/ways/README.md, 3 and 6).
use super::{ChangePlan, ChangeRefused, Domain, Env, Limits, forge, tasks};
use crate::route::{Decision, Delegate, work};
use crate::{ChangeCall, ChangeLlm, ChangeQuestions, StartWork, WorkCommand};
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_ways::work::models::filter_change_choice;
use temper_protocol_temper_dir as dir;

const LANDING: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
const MINE: &[u8] = b"branch mine: in a way the goal's closer lands its held branch whole";
const NO_PARENT: &[u8] = b"the recipe lands into parent, but the parent holds no branch in this repository";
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
    let values = work::Making { call: &call, requester: work::Requester::Task(task), offer: None, caller: None };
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
    super::change_plan_authority(Some(&caller.context), context, changes)?;
    let Ok(count) = u32::try_from(changes.len()) else { return Err(ChangeRefused::Refusal(tasks::Refusal::Batch)) };
    if count == 0 {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    }
    let rooms = super::change_task_rooms(env, context, count)?;
    let spend = super::change_batch_spend(context, count)?;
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
        member.dependencies = super::change_dependencies(change, earlier)?;
        batch.push(member).expect("one creation per change");
    }
    Ok(ChangePlan { batch: batch.into_boxed(), ignored: ignored.into_boxed() })
}

fn repository(domain: &Domain, project: u32, change: &ChangeCall) -> Result<forge::Repository, ChangeRefused> {
    let repository = match super::change_repository(domain, project, change.repository.as_deref()) {
        Ok(repository) => repository,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    super::refuse_named_branch(&repository, change)?;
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

pub(super) use temper_engine_domain_ways::work::change::change_text;

pub(super) fn destination(
    domain: &Domain,
    env: &Env<Limits>,
    parent: Option<u64>,
    repository: &forge::Repository,
    into: dir::Into,
) -> Result<Box<[u8]>, ChangeRefused> {
    match into {
        dir::Into::Base => Ok(repository.landing.clone()),
        dir::Into::Parent => {
            let Some(parent) = parent else { return Err(ChangeRefused::Words(NO_PARENT.into())) };
            super::held_goal_branch(domain, env, parent, repository)?.ok_or(ChangeRefused::Words(NO_PARENT.into()))
        }
    }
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

/// The holder's branch recipe, not the closer's
/// (temper/docs/design/domain/forge/branches-closer.md, 1).
pub(super) fn held_recipe(row: &tasks::RunContext) -> Option<&[u8]> {
    let work = row.recipes.as_ref()?;
    let recipe = work.named(row.recipe.as_deref()?)?;
    change_text(&recipe.parameters, temper_engine_domain_ways::RECIPE_CHANGE)
}

pub(super) fn held_destination(
    domain: &Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    repository: &forge::Repository,
    text: &[u8],
) -> Result<Box<[u8]>, ChangeRefused> {
    let Ok(recipe) = dir::read_change(text) else { return Err(BAD_CHANGE) };
    let parent = match row.requester {
        tasks::Party::Task(parent) => Some(parent),
        tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
    };
    destination(domain, env, parent, repository, recipe.into)
}

/// Supply a goal hold's non-default base to the forge, including on restore.
pub(super) fn goal_base(
    domain: &Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    name: &forge::Name,
) -> Option<forge::GoalBase> {
    let text = held_recipe(row)?;
    let repository =
        domain.forge.repository(skein_forge::api::Repository { forge: name.forge, repository: name.repository })?;
    let base = match held_destination(domain, env, row, repository, text) {
        Ok(base) if base == repository.landing => return None,
        Ok(base) => base,
        Err(ChangeRefused::Refusal(_)) => {
            return Some(forge::GoalBase::Refused(b"its branch recipe has no valid base".as_slice().into()));
        }
        Err(ChangeRefused::Words(words)) => return Some(forge::GoalBase::Refused(words)),
    };
    let what = super::branch_what(&base, env.limits.forge.name_bytes).expect("validated parent branch");
    Some(forge::GoalBase::Parent(forge::Name { forge: name.forge, repository: name.repository, what }))
}

struct Binding<'a> {
    project: u32,
    way: &'a [u8],
    revision: u64,
}

struct Setup<'a> {
    task: u64,
    context: &'a tasks::DelegationContext,
    change: &'a ChangeCall,
    repository: &'a forge::Repository,
    base: Box<[u8]>,
    text: Option<Box<[u8]>>,
    llm: ChangeLlm,
}

fn prepare(domain: &Domain, env: &Env<Limits>, member: &mut Delegate, setup: Setup<'_>) -> Result<(), ChangeRefused> {
    let Setup { task, context, change, repository, base, text, llm } = setup;
    if change.branch.is_some() {
        return Err(ChangeRefused::Words(MINE.into()));
    }
    if let Some(landing) = &change.landing
        && super::change_landing(domain, env, task, repository, Some(landing))? != base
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
    super::change_repairs(domain, env, change, repository, &base)?;
    let authority = &mut member.authority;
    authority.grants = match super::change_grants(domain, env, repository, &authority.grants, false, false) {
        Ok(grants) => grants,
        Err(why) => return Err(ChangeRefused::Refusal(why)),
    };
    authority.delegation.tasks =
        authority.delegation.tasks.min(super::change_task_limit(env)).min(context.tasks_left.saturating_sub(1));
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
            .push(tasks::Parameter::Bytes { name: 11, value: super::change_llm::spell(None, &llm) })
            .or(Err(BAD_CHANGE))?;
    }
    if let Err(why) = super::add_change_options(&mut parameters, change) {
        return Err(ChangeRefused::Refusal(why));
    }
    member.spec.parameters = parameters.into_boxed();
    Ok(())
}

fn tool_values(
    domain: &Domain,
    binding: Binding<'_>,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    recipe: &mut dir::WayChange,
    ignored: &mut List<Box<[u8]>>,
) -> Result<ChangeLlm, ChangeRefused> {
    if let Some(questions) = &change.questions {
        recipe.questions = match questions {
            ChangeQuestions::None => dir::Questions::None,
            ChangeQuestions::Up => dir::Questions::Up,
        };
    }
    if let Some(number) = change.producer {
        let Some(charter) = domain.work_settings.offered(number) else {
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
    let charters = domain.forge.charters();
    let producing =
        if llm.producer.is_some() { producer(domain, binding, recipe.producer.as_ref())? } else { charters.change };
    model_hints(domain, (producing, charters.review), context.authority.models, &mut llm, ignored);
    Ok(llm)
}

/// The two optional choices name models the selected charters and caller allow.
pub(super) fn model_hints(
    domain: &Domain,
    (producer, review): (u32, u32),
    allowed: tasks::Models,
    llm: &mut ChangeLlm,
    ignored: &mut List<Box<[u8]>>,
) {
    for (number, role, choice) in
        [(producer, b"producer".as_slice(), &mut llm.producer), (review, b"review", &mut llm.review)]
    {
        filter_change_choice(domain.work_settings.offered(number), domain.models(), allowed, role, choice, ignored);
    }
}

fn producer(domain: &Domain, binding: Binding<'_>, producer: Option<&dir::GateCharter>) -> Result<u32, ChangeRefused> {
    let Some(choice) = producer else { return Ok(domain.forge.charters().change) };
    let reference = match choice.scope {
        dir::CharterScope::Deployment => {
            return domain
                .work_settings
                .offered_named(&choice.name)
                .ok_or(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        dir::CharterScope::Project => tasks::CharterRef::Project(choice.name.clone()),
        dir::CharterScope::Composed => {
            tasks::CharterRef::Composed { way: binding.way.into(), recipe: choice.name.clone() }
        }
    };
    let refused = ChangeRefused::Refusal(tasks::Refusal::Executor);
    let Some(set) = domain.work_settings.set(binding.project, binding.revision) else { return Err(refused) };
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
    domain.work_settings.offered_named(settings).ok_or(refused)
}
