//! A finding repair starts a work beneath the triager (temper/docs/design/domain/red-repairs.md, 4.3).
use super::{
    Decision, Domain, Env, Limits, Making, Member, Refusal, Requester, Selection, StartRecipe, members, offers, tasks,
};
use alloc::boxed::Box;
use jig_domain_contract::settings::Roster;
use skein_lib::{Decimal, bytes};
use temper_engine_domain_forge as forge;
use temper_engine_domain_procedures::{change::ChangeRefused, recipe_terms, work_tools};
use temper_engine_domain_ways::{
    Resolved, WorkValues,
    work::offers::{self as catalog, Origin, StartExecutor},
};
use temper_protocol_temper_dir as dir;
use temper_protocol_ways::Grant;

pub(in crate::route) struct Triager<'a> {
    pub requester: tasks::Party,
    pub words: &'a [u8],
}

struct Selected {
    person: u64,
    way: dir::Way,
    origin: Origin,
    grant: Option<Grant>,
}

fn select(
    domain: &Domain,
    project: u32,
    triager: Triager<'_>,
    wanted: Option<&[u8]>,
    by_task: bool,
) -> Result<Selected, Box<[u8]>> {
    let grant = if !by_task && wanted.is_some() {
        None
    } else {
        match temper_protocol_ways::read_grant(triager.words) {
            Ok(grant) => grant,
            Err(fault) if by_task => {
                return Err(role_words(work_tools::ask_person(&[&work_tools::grant_fault(&fault)])));
            }
            Err(_) => None,
        }
    };
    if let Some(name) = wanted
        && by_task
    {
        if grant.is_none() {
            return Err(role_words(work_tools::ask_person(&[b"way: this standing role has no grant"])));
        }
        if !work_tools::allowed(grant.as_ref(), name) {
            return Err(role_words(work_tools::disallowed(grant.as_ref(), name)));
        }
    }
    let tasks::Party::Person(person) = triager.requester else {
        return Err(role_words(work_tools::ask_person(&[b"the task has no person requester"])));
    };
    let catalog = match offers::catalog(domain, project) {
        Ok(catalog) => catalog,
        Err(Refusal::Unread) => {
            return Err(bytes::concat(&[
                b"project ",
                Decimal::of(u64::from(project)).as_bytes(),
                b"'s ways are not read yet; repair again once they are",
            ]));
        }
        Err(why) => return Err(refusal(why, by_task)),
    };
    let way = if let Some(name) = wanted {
        offers::named(domain, project, &catalog, name)
    } else if let Some(grant) = &grant {
        match catalog::granted(&catalog, &grant.ways) {
            Ok(Some(way)) => Ok(way),
            Ok(None) => {
                return Err(role_words(work_tools::ask_person(&[b"none of the granted ways is offered for a start"])));
            }
            Err(why) => Err(why),
        }
    } else {
        offers::select(domain, project, &catalog, None)
    };
    let way = match way {
        Ok(way) => way,
        Err(why) => return Err(refusal(why, by_task)),
    };
    if let Err(why) = catalog::check_words_start(&way) {
        return Err(refusal(why, by_task));
    }
    Ok(Selected { person, way, origin: catalog.origin(), grant })
}

fn role_words(why: ChangeRefused) -> Box<[u8]> {
    match why {
        ChangeRefused::Refusal(why) => why.words(),
        ChangeRefused::Words(words) => words,
    }
}

fn refusal(why: Refusal, by_task: bool) -> Box<[u8]> {
    role_words(if by_task { work_tools::role_refused(why) } else { work_tools::refused(why) })
}

#[derive(Debug)]
pub(in crate::route) struct Start<'a> {
    pub triager: &'a tasks::RunContext,
    pub context: &'a tasks::DelegationContext,
    pub repository: &'a forge::Repository,
    pub wanted: Option<&'a [u8]>,
    pub by_task: bool,
    pub roster: Option<&'a Roster>,
}

pub(in crate::route) fn prepare(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    start: Start<'_>,
    words: Box<[u8]>,
) -> Result<Member, Box<[u8]>> {
    let project = start.context.project;
    let triager = start.triager;
    let Selected { person, way, origin, grant } = select(
        domain,
        project,
        Triager { requester: triager.requester, words: &triager.spec.words },
        start.wanted,
        start.by_task,
    )?;
    let selection =
        Selection { person, start: StartRecipe::Way(way), origin, grant: grant.as_ref(), roster: start.roster };
    let resolved = match super::resolution(domain, env, decision, project, &selection, &WorkValues::EMPTY) {
        Ok(resolved) => resolved,
        Err(why) => return Err(refusal(why, start.by_task)),
    };
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolved start");
    let connector = domain.config.forge_connector;
    let executor = check_executor(connector, &resolved, recipe)?;
    let mut call = work_tools::creation(project, words);
    if super::takes_repository(connector, recipe) {
        let repository = start.repository;
        call.repository =
            Some(forge::DraftRepository { owner: repository.owner.clone(), name: repository.name.clone() });
    }
    let values =
        Making { call: &call, requester: Requester::Task(triager.task), offer: None, caller: Some(start.context) };
    let mut member = match members::fill(domain, env.wall, values, None, &resolved.recipes, recipe) {
        Ok(member) => member,
        Err(why) => return Err(refusal(why, start.by_task)),
    };
    if executor == StartExecutor::Change
        && let Err(why) = narrow_change(domain, env, &start, &mut member.delegate, recipe.kinds.contains(&2))
    {
        return Err(role_words(why));
    }
    member.delegate.recipes = Some(Box::new(resolved.recipes));
    Ok(member)
}

fn narrow_change(
    domain: &Domain,
    env: &Env<Limits>,
    start: &Start<'_>,
    delegate: &mut jig_domain_core::Delegate,
    direct: bool,
) -> Result<(), ChangeRefused> {
    use temper_engine_domain_procedures::catch_up;
    use temper_engine_domain_ways::work::change::change_text;
    let text = change_text(&delegate.spec.parameters, forge::WAY_CHANGE).expect("a resolved change carries its text");
    let recipe = dir::read_change(text).expect("the resolved change text reads");
    let repository = start.repository;
    let base = catch_up::destination(&domain.forge, env, None, repository, recipe.into)?;
    recipe_terms::prepare(
        &domain.forge,
        domain.config.forge_connector,
        env,
        delegate,
        recipe_terms::Setup {
            task: start.triager.task,
            context: start.context,
            change: &crate::ChangeCall::words(Box::new([]), None),
            repository,
            base,
            text: None,
            llm: crate::ChangeLlm::default(),
            direct,
        },
    )
}

pub(in crate::route) fn funded(
    delegate: jig_domain_core::Delegate,
    context: &tasks::DelegationContext,
    budgets: jig_domain_contract::settings::Budgets,
) -> Result<jig_domain_core::Delegate, Box<[u8]>> {
    if delegate.budget == super::people::Budget::Named {
        return Ok(delegate);
    }
    let spend = match delegate.executor {
        tasks::Executor::Agent { .. } => match super::super::goal::goal_spend(context, budgets) {
            Ok(spend) => spend,
            Err(why) => return Err(why.words()),
        },
        tasks::Executor::Procedure { .. } => {
            match temper_engine_domain_procedures::change::change_batch_spend(context, 1, budgets) {
                Ok(spend) => spend,
                Err(why) => return Err(role_words(why)),
            }
        }
        tasks::Executor::Person(_) | tasks::Executor::Job { .. } => unreachable!("only a change or an agent repairs"),
    };
    Ok(work_tools::task_member(delegate, spend))
}

pub(in crate::route) fn budget(
    domain: &Domain,
    env: &Env<Limits>,
    project: u32,
    triager: Triager<'_>,
    roster: Option<&Roster>,
    left: u64,
) -> Result<u64, Box<[u8]>> {
    let Selected { person, way, origin, grant } = select(domain, project, triager, None, true)?;
    let selection = Selection { person, start: StartRecipe::Way(way), origin, grant: grant.as_ref(), roster };
    let resolved = match super::resolution_current(domain, env, project, &selection, &WorkValues::EMPTY) {
        Ok(resolved) => resolved,
        Err(why) => return Err(refusal(why, true)),
    };
    let recipe = resolved.recipes.named(&resolved.start).expect("the resolved start");
    check_executor(domain.config.forge_connector, &resolved, recipe)?;
    Ok(match recipe.template.budget {
        tasks::TemplateBudget::Given => left / 2,
        tasks::TemplateBudget::Amount(amount) => amount,
        tasks::TemplateBudget::AsAllowed { cap } => (left / 2).min(cap.unwrap_or(u64::MAX)),
    })
}

fn check_executor(connector: u16, resolved: &Resolved, recipe: &tasks::Recipe) -> Result<StartExecutor, Box<[u8]>> {
    let executor = catalog::recipe_executor(recipe, connector, temper_engine_domain_translate::CHANGE_CODE);
    match executor {
        StartExecutor::Agent | StartExecutor::Change => Ok(executor),
        StartExecutor::Gathering | StartExecutor::Person => Err(bytes::concat(&[
            b"way `",
            &resolved.recipes.name,
            b"` starts with ",
            executor.subject(),
            b"; a repair starts a way whose start is an agent or a change",
        ])),
    }
}
