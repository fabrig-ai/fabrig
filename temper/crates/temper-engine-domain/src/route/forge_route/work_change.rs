//! Change tool creations take their recipe and branch destination from the work's record.
use super::{Budgets, ChangePlan, ChangeRefused, Domain, Env, Limits, forge, tasks};
use crate::route::{Decision, Delegate, work};
use crate::{ChangeCall, ChangeLlm};
use alloc::boxed::Box;
use skein_lib::List;
use temper_engine_domain_procedures::recipe_terms::{self, Binding, Setup};
use temper_engine_domain_procedures::start_work;
use temper_engine_domain_ways::work::branch;
use temper_engine_domain_ways::work::offers::{StartExecutor, check_words_start, start_executor, start_recipe};
use temper_protocol_temper_dir as dir;

const BAD_CHANGE: ChangeRefused = ChangeRefused::Refusal(tasks::Refusal::Spec);

pub(in crate::route) enum Standing {
    Delegate(ChangePlan),
    Propose { batch: Box<[Delegate]>, reason: Box<[u8]> },
}

pub(in crate::route) fn standing(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    caller: &jig_domain_contract::requests::Caller,
    changes: &[ChangeCall],
    start: bool,
) -> Result<Standing, ChangeRefused> {
    let task = caller.context.task;
    let context = &caller.delegation;
    let grant = work::tool::grant(&caller.context)?;
    for change in changes {
        work::tool::check_grant(grant.as_ref(), &change.work, change.recipe.is_some(), Some(change))?;
    }
    if !start {
        temper_engine_domain_procedures::change::change_plan_authority(&caller.context, context, changes)?;
    }
    let Ok(count) = u32::try_from(changes.len()) else { return Err(ChangeRefused::Refusal(tasks::Refusal::Batch)) };
    if count == 0 {
        return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
    }
    let rooms = temper_engine_domain_procedures::change::change_task_rooms(env, context, count)?;
    let budgets = domain.deployment().budgets;
    let spend = temper_engine_domain_procedures::change::change_batch_spend(context, count, budgets)?;
    let mut batch = List::with_capacity(count);
    let mut ignored = List::with_capacity(count.saturating_mul(2));
    for (index, change) in changes.iter().enumerate() {
        let mut context = context.clone();
        if count > 1 {
            context.tasks_left = rooms.get(index).expect("one share per change").saturating_add(1);
        }
        let mut call = work::tool::creation(context.project, change.words.clone());
        work::tool::apply(&mut call, &change.work);
        let selected = work::tool::select(domain, caller, &call, grant.as_ref())?;
        if let Err(why) = check_words_start(selected.way()) {
            return Err(temper_engine_domain_procedures::work_tools::role_refused(why));
        }
        let executor = start_executor(start_recipe(selected.way()));
        if budgets == Budgets::On
            && (executor == StartExecutor::Change || (start && executor != StartExecutor::Gathering))
            && spend <= domain.work_settings.minimum_spend()
        {
            return Err(ChangeRefused::Refusal(tasks::Refusal::Funding));
        }
        if executor != StartExecutor::Change {
            start_work::check_fields(change, selected.way(), executor, start)?;
            if let Some(name) = &change.repository {
                call.repository = Some(start_work::named_repository(name)?);
            }
            let mut member = work::tool::prepare(domain, env, decision, caller, &call, grant.as_ref(), selected)?;
            if executor == StartExecutor::Gathering {
                if count != 1 {
                    return Err(ChangeRefused::Refusal(tasks::Refusal::Batch));
                }
                let reason =
                    crate::route::goal::gathering_reason(&member, skein_lib::usize_of(env.limits.tasks.message_bytes))?;
                return Ok(Standing::Propose { batch: Box::new([member]), reason });
            }
            member.dependencies = temper_engine_domain_procedures::change::change_dependencies(
                change,
                changes.get(..index).expect("earlier changes in the same call"),
            )?;
            batch.push(work::tool::task_member(member, spend)).expect("one creation per change call member");
            continue;
        }
        let repository = repository(domain, context.project, change)?;
        call.repository =
            Some(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() });
        let member = work::tool::prepare(domain, env, decision, caller, &call, grant.as_ref(), selected)?;
        let mut member = work::tool::task_member(member, spend);
        let mut recipe = read(&member)?;
        let work = member.recipes.as_ref().expect("a way start has recipes");
        let binding = Binding { project: context.project, way: &work.name, revision: work.revision };
        let llm = tool_values(domain, binding, &context, change, &mut recipe, &mut ignored)?;
        let text = if change.producer.is_some() { Some(dir::write_change(&recipe)) } else { None };
        let base = destination(domain, env, None, &repository, recipe.into)?;
        let direct = if let Some(name) = &member.recipe {
            work.named(name).expect("resolved start recipe").kinds.contains(&2)
        } else {
            true
        };
        let setup = Setup { task, context: &context, change, repository: &repository, base, text, llm, direct };
        prepare(domain, env, &mut member, setup)?;
        let earlier = changes.get(..index).expect("earlier changes in the same call");
        member.dependencies = temper_engine_domain_procedures::change::change_dependencies(change, earlier)?;
        batch.push(member).expect("one creation per change");
    }
    Ok(Standing::Delegate(ChangePlan { batch: batch.into_boxed(), ignored: ignored.into_boxed() }))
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

/// Rebind a restored goal hold once jig tells its context, including a refusal if it has no branch recipe.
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

/// The handed input sets only the starting commit, not the recipe's catch-up base.
pub(super) fn goal_base(
    domain: &Domain,
    env: &Env<Limits>,
    row: &tasks::RunContext,
    name: &forge::Name,
) -> Option<forge::GoalBase> {
    if let Some(base) = catch_up::goal_base(&domain.forge, env, row, name) {
        return Some(base);
    }
    let work = row.recipes.as_ref()?;
    if let Some(tag) = branch::repository(&work.parameters)
        && tag != forge::tag(name.forge, name.repository)
    {
        return Some(forge::GoalBase::Refused(b"its start belongs to another repository".as_slice().into()));
    }
    if let Some(source) = branch::source(row, env.limits.forge.name_bytes) {
        return Some(forge::GoalBase::Source { project: row.project, branch: source.branch, at: source.at });
    }
    Some(forge::GoalBase::Offered(branch::offered_branch(row)?))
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

#[cfg(test)]
mod tests {
    use super::*;
    use skein_lib::Queue;
    use temper_engine_step_kit::{goal_hold, project_charters::owned_repository};

    #[test]
    fn restoring_a_legacy_hold_does_not_bind_the_landing_branch() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let repository = owned_repository(1);
        let provider = repository.provider;
        let branch = forge::routing::tree_branch(
            &repository,
            goal_hold::HOLDER,
            b'g',
            goal_hold::HOLDER,
            None,
            env.limits.forge.name_bytes,
        )
        .expect("the goal's managed branch");
        let name = forge::Name {
            forge: provider.forge,
            repository: provider.repository,
            what: forge::routing::branch_what(&branch, env.limits.forge.name_bytes).expect("goal branch name"),
        };
        let resource = forge::routing::hub_name(domain.config.forge_connector, &name, &env.limits.tasks)
            .expect("goal branch resource");
        let mut holder = goal_hold::holder(Box::new([]));
        holder.recipe = None;
        holder.recipes = None;
        holder.work_root = None;
        holder.phase = tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report {
            raised: Box::new([]),
            words: Box::new([]),
        }));
        domain.forge.restore_begin(env.wall);
        for record in [
            forge::Stored::Repository(repository),
            forge::Stored::Hold(forge::Hold {
                name,
                task: holder.task,
                writer: None,
                beside: None,
                caught_up: None,
                start_head: None,
                dot_goal: forge::DotGoal::Unrecorded,
                design_writers: Box::new([]),
                drift: None,
            }),
        ] {
            forge::step(
                &mut domain.forge,
                &crate::translate::environment_forge(&env),
                forge::Event::Restore { record },
                &mut Queue::uncapped(),
            );
        }
        restore_holder_base(&mut domain, &env, &resource, &holder);
        assert_eq!(domain.forge.close_base(provider, &branch, &env.limits.forge), None);
    }

    const CHANGE_TEXT: &[u8] = b"into = 'base'\nquestions = 'none'\nhanded = true\ngates = []\nrules = []\nlanding = { ci = false, up_to_date = false, approvals = [] }\n";
    const PIN: [u8; 32] = [0x73; 32];

    /// What a start handed to the work: nothing, an offered commit, or a source branch, in a repository.
    type Handed = fn(&mut tasks::Recipes, u64, &[u8]);

    fn keep(recipes: &mut tasks::Recipes, tag: u64, source: &[u8]) {
        branch::keep_repository(recipes, tag);
        branch::keep_source(recipes, source);
    }

    fn nothing(_: &mut tasks::Recipes, _: u64, _: &[u8]) {}

    fn pinned(recipes: &mut tasks::Recipes, _: u64, _: &[u8]) {
        branch::pin_branch(recipes, PIN);
    }

    fn both(recipes: &mut tasks::Recipes, tag: u64, source: &[u8]) {
        branch::pin_branch(recipes, PIN);
        keep(recipes, tag, source);
    }

    fn foreign(recipes: &mut tasks::Recipes, tag: u64, source: &[u8]) {
        keep(recipes, tag.saturating_add(1), source);
    }

    #[test]
    fn a_goals_start_is_the_source_the_offered_commit_or_nothing_and_a_foreign_repository_is_refused() {
        let (mut domain, env) = crate::tests::resume_fixture::root();
        let repository = owned_repository(1);
        let provider = repository.provider;
        let tag = forge::tag(provider.forge, provider.repository);
        let branch = forge::routing::tree_branch(
            &repository,
            goal_hold::HOLDER,
            b'g',
            goal_hold::HOLDER,
            None,
            env.limits.forge.name_bytes,
        )
        .expect("the goal's managed branch");
        let name = forge::Name {
            forge: provider.forge,
            repository: provider.repository,
            what: forge::routing::branch_what(&branch, env.limits.forge.name_bytes).expect("goal branch name"),
        };
        domain.forge.restore_begin(env.wall);
        forge::step(
            &mut domain.forge,
            &crate::translate::environment_forge(&env),
            forge::Event::Restore { record: forge::Stored::Repository(repository) },
            &mut Queue::uncapped(),
        );
        let at_pin = skein_lib::bytes::concat(&[b"person-edit:", &forge::commit_text(&PIN)]);
        let source = |branch: &[u8], at| Some(forge::GoalBase::Source { project: 1, branch: branch.into(), at });
        let rows: [(&str, Handed, &[u8], Option<forge::GoalBase>); 6] = [
            ("nothing handed: the landing tip", nothing, b"", None),
            ("an offered commit", pinned, b"", Some(forge::GoalBase::Offered(PIN))),
            ("a source branch", keep, b"person-edit", source(b"person-edit", None)),
            ("a source branch at a commit", keep, &at_pin, source(b"person-edit", Some(PIN))),
            ("a source before an offered commit", both, b"person-edit", source(b"person-edit", None)),
            (
                "a source in another repository",
                foreign,
                b"person-edit",
                Some(forge::GoalBase::Refused(b"its start belongs to another repository".as_slice().into())),
            ),
        ];
        for (what, hand, from, expected) in rows {
            let mut holder = goal_hold::holder(Box::new([tasks::Parameter::Bytes {
                name: temper_engine_domain_ways::RECIPE_CHANGE,
                value: CHANGE_TEXT.into(),
            }]));
            hand(holder.recipes.as_deref_mut().expect("the work's recipes"), tag, from);
            assert_eq!(goal_base(&domain, &env, &holder, &name), expected, "{what}");
        }
        let mut unbound = goal_hold::holder(Box::new([]));
        unbound.recipe = None;
        let refused = Some(forge::GoalBase::Refused(b"its holder has no branch recipe".as_slice().into()));
        assert_eq!(goal_base(&domain, &env, &unbound, &name), refused, "a holder with no branch recipe");
    }
}
