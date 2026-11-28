//! Change tool creations take their recipe and branch destination from the work's record
//! (temper/docs/design/domain/ways/README.md, 3 and 6).
use super::{ChangePlan, ChangeRefused, Domain, Env, Limits, forge, tasks, way_change};
use crate::route::{Decision, Delegate, work};
use crate::{ChangeCall, ChangeLlm, ChangeQuestions, StartWork, WorkCommand};
use alloc::boxed::Box;
use skein_lib::{List, bytes};
use temper_protocol_temper_dir as dir;

const LANDING: &[u8] = b"landing: the recipe decides where this change lands; omit landing or name that branch";
const MINE: &[u8] = b"branch mine: in a way the goal's closer lands its held branch whole";
const NO_PARENT: &[u8] = b"the recipe lands into parent, but the parent holds no branch in this repository";
const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);

pub(super) fn member(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    context: &tasks::DelegationContext,
    change: &ChangeCall,
    spend: u64,
    ignored: &mut List<Box<[u8]>>,
) -> Result<Delegate, ChangeRefused> {
    let repository = repository(domain, context.project, change)?;
    let mut call = creation(&repository, change);
    call.values.budget = Some(tasks::TemplateBudget::Amount(spend));
    let values = work::Making { call: &call, requester: work::Requester::Task(task) };
    let mut member = match work::make(domain, task, change.recipe.as_deref(), values) {
        Ok(member) => member.delegate,
        Err(why) => return Err(work::tool::refused(why)),
    };
    let mut recipe = read(&member)?;
    let llm = tool_values(domain, task, context, change, &mut recipe, ignored)?;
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
    task: u64,
    context: &tasks::DelegationContext,
    changes: &[ChangeCall],
) -> Result<ChangePlan, ChangeRefused> {
    for change in changes {
        if change.recipe.is_some()
            || change.producer.is_some()
            || change.questions.is_some()
            || change.llm_present
            || change.llm != ChangeLlm::default()
        {
            return Err(ChangeRefused::Words(work::tool::ROLE_GRANT.into()));
        }
    }
    super::change_plan_authority(domain, task, context, changes)?;
    let Ok(count) = u32::try_from(changes.len()) else { return Err(ChangeRefused::Refusal(tasks::Refusal::Batch)) };
    if count == 0 {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    }
    let rooms = super::change_task_rooms(env, context, count)?;
    let spend = super::change_batch_spend(context, count)?;
    let mut batch = List::with_capacity(count);
    for (index, change) in changes.iter().enumerate() {
        let repository = repository(domain, context.project, change)?;
        let mut member = work::tool::start(domain, env, decision, task, creation(&repository, change), spend)?;
        let base = destination(domain, env, None, &repository, read(&member)?.into)?;
        let mut context = context.clone();
        if count > 1 {
            context.tasks_left = rooms.get(index).expect("one share per change").saturating_add(1);
        }
        let setup = Setup {
            task,
            context: &context,
            change,
            repository: &repository,
            base,
            text: None,
            llm: ChangeLlm::default(),
        };
        prepare(domain, env, &mut member, setup)?;
        let earlier = changes.get(..index).expect("earlier changes in the same call");
        member.dependencies = super::change_dependencies(change, earlier)?;
        batch.push(member).expect("one creation per change");
    }
    Ok(ChangePlan { batch: batch.into_boxed(), ignored: Box::new([]) })
}

fn repository(domain: &Domain, project: u32, change: &ChangeCall) -> Result<forge::Repository, ChangeRefused> {
    match super::change_repository(domain, project, change.repository.as_deref()) {
        Ok(repository) => Ok(repository),
        Err(why) => Err(ChangeRefused::Refusal(why)),
    }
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

pub(super) fn change_text(parameters: &[tasks::Parameter], name: u32) -> Option<&[u8]> {
    for parameter in parameters {
        if let tasks::Parameter::Bytes { name: number, value } = parameter
            && *number == name
        {
            return Some(value);
        }
    }
    None
}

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
    for mut parameter in core::mem::replace(&mut member.spec.parameters, Box::new([])) {
        if let tasks::Parameter::Bytes { name, value } = &mut parameter {
            if *name == 2 {
                value.clone_from(&base);
            } else if *name == forge::WAY_CHANGE
                && let Some(text) = &text
            {
                value.clone_from(text);
            }
        }
        parameters.push(parameter).or(Err(BAD_CHANGE))?;
    }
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
    task: u64,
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
        let engine = domain.engine.core();
        let Some(charter) = engine.charter(number) else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        let Some(name) = &charter.name else {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        };
        if !context.authority.delegation.kinds.contains(&tasks::AuthorityExecutor::Charter(number)) {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
        }
        recipe.producer = Some(dir::GateCharter { name: name.clone(), scope: dir::CharterScope::Deployment });
    }
    let mut llm = change.llm.clone();
    if llm.producer.is_some() {
        let producer = producer(domain, task, recipe.producer.as_ref())?;
        filter_llm(domain, context.authority.models, producer, b"producer", &mut llm.producer, ignored);
    }
    filter_llm(domain, context.authority.models, domain.forge.charters().review, b"review", &mut llm.review, ignored);
    Ok(llm)
}

fn producer(domain: &Domain, task: u64, producer: Option<&dir::GateCharter>) -> Result<u32, ChangeRefused> {
    let fallback = domain.forge.charters().change;
    let Some(choice) = producer else { return Ok(fallback) };
    let Some(charter) = way_change::charter(domain, task, choice.clone()) else {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Executor));
    };
    let (executor, _, reference) = charter.delegate(fallback);
    let tasks::Executor::Agent { charter } = executor else { unreachable!("a producer is an agent") };
    if let Some(reference) = reference {
        return work::tool::charter_number(domain, task, &reference)
            .ok_or(ChangeRefused::Refusal(tasks::Refusal::Executor));
    }
    Ok(charter)
}

fn filter_llm(
    domain: &Domain,
    models: tasks::Models,
    charter: u32,
    role: &[u8],
    choice: &mut Option<tasks::LlmChoice>,
    ignored: &mut List<Box<[u8]>>,
) {
    let Some(named) = choice.as_ref() else { return };
    let Err(tasks::Refusal::Llm { model, why }) = domain.tasks().check_llm(charter, models, named) else { return };
    let number = skein_lib::Decimal::of(u64::from(model));
    let name = match domain.models().get(usize::from(model)) {
        Some(configured) if !configured.is_hole() => configured.name.as_ref(),
        Some(_) | None => number.as_bytes(),
    };
    let what = match why {
        tasks::LlmFault::Effort => b"effort for model".as_slice(),
        tasks::LlmFault::Speed => b"speed for model",
        tasks::LlmFault::Unconfigured | tasks::LlmFault::Charter | tasks::LlmFault::Authority => b"model",
        tasks::LlmFault::Procedure | tasks::LlmFault::Repeated => b"choice for model",
    };
    ignored
        .push(bytes::concat(&[
            b"Ignored ",
            role,
            b" llm: ",
            what,
            b" ",
            name,
            b" is not offered by its charter or authority.",
        ]))
        .expect("one notice per change role");
    *choice = None;
}
