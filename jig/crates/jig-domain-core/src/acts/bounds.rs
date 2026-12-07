//! Factual direct bounds and the policy holder for supported widening drafts (domain/authority-checks.md, 1).
use crate::{
    Core, Limits,
    acts::{Admission, Beyond, Bounds, Recipient, standing},
    translate,
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Queue, Wall};

pub(crate) fn recipient(core: &Core, project: u32, kind: authority::ProposalKind) -> Option<Recipient> {
    super::policy_recipient(&core.authority, project, kind)
}

pub(crate) fn creating(
    core: &Core,
    limits: &Limits,
    party: u64,
    project: u32,
    held: Option<people::Role>,
) -> Admission {
    let Some(held) = held else {
        return Admission::Refused(people::Refusal::Role { held });
    };
    let Some(role) = core.authority.role(project, held.number()) else {
        return Admission::Refused(people::Refusal::Role { held: Some(held) });
    };
    if !role.requests.allows(authority::RequestKind::Create) {
        return Admission::Refused(people::Refusal::Role { held: Some(held) });
    }
    let (_, pool) = core.person_pool(project, party);
    let pool_left =
        pool.budget.saturating_sub(pool.spent.saturating_add(pool.spent_below).saturating_add(pool.reserved));
    let budget = pool_left.min(role.authority.budget.spend);
    let policy = core.authority.policy(project).expect("role belongs to policy");
    let maximum_budget = policy
        .period_spend
        .min(core.authority.rules().period_spend)
        .min(policy.ceiling.budget.spend)
        .min(core.authority.rules().ceiling.budget.spend);
    let maximum_deadline = earliest(policy.ceiling.budget.deadline, core.authority.rules().ceiling.budget.deadline);
    let canonical_deadline = earliest(role.authority.budget.deadline, maximum_deadline);
    let (charters, procedures) = match creating_executors(core, limits, party, project, held, canonical_deadline) {
        Ok(executors) => executors,
        Err(why) => return Admission::Refused(why),
    };
    let beyond = match recipient(core, project, authority::ProposalKind::Batch) {
        Some(to) => Beyond::Proposed { to },
        None => Beyond::Refused(unproposable()),
    };
    let given = crate::task_authority(&core.creating_authority(project, party, held, limits.tasks.tree_tasks));
    let Ok(authority) = crate::documents::act_authority(limits, &given) else {
        return Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority });
    };
    Admission::Bounded {
        within: Bounds::Create {
            authority: Box::new(authority),
            pool_left,
            charters,
            procedures,
            latest: role.authority.budget.deadline,
            budget,
            maximum_budget,
            maximum_deadline,
        },
        beyond,
    }
}

fn creating_executors(
    core: &Core,
    limits: &Limits,
    party: u64,
    project: u32,
    held: people::Role,
    canonical_deadline: Option<Wall>,
) -> Result<(List<u32>, List<super::CreateProcedure>), people::Refusal> {
    let role = core.authority.role(project, held.number()).expect("creating role");
    let mut charters = List::with_capacity(limits.documents.lines);
    let mut procedures = List::with_capacity(limits.documents.lines);
    if core.effects.projections().len() < limits.tasks.tasks {
        let creator = Creator { project, person: party, role: held };
        let mut sample = None;
        for number in core.settings.current().offered_charters() {
            let executor = tasks::Executor::Agent { charter: number };
            if sample_start(core, creator, executor, canonical_deadline, limits.tasks.tree_tasks, &mut sample)
                && charters.push(number).is_err()
            {
                return Err(people::Refusal::Limit { which: people::LimitKind::Authority });
            }
        }
        for kind in &role.authority.delegation.kinds {
            let authority::Executor::Procedure(procedure) = kind else { continue };
            for connector in core.config.connectors().iter().copied().chain(core::iter::once(crate::RECURRING)) {
                if connector == crate::RECURRING && *procedure != crate::GATHERING {
                    continue;
                }
                let executor = tasks::Executor::Procedure { connector, code: *procedure };
                let supported =
                    sample_start(core, creator, executor, canonical_deadline, limits.tasks.tree_tasks, &mut sample);
                if supported && procedures.push(super::CreateProcedure { connector, code: *procedure }).is_err() {
                    return Err(people::Refusal::Limit { which: people::LimitKind::Authority });
                }
            }
        }
    }
    Ok((charters, procedures))
}

pub(super) fn amend_preflight(
    core: &Core,
    limits: &Limits,
    party: u64,
    task: u64,
    held: Option<people::Role>,
) -> Result<(), people::Refusal> {
    amend_preflight_in(core, limits, party, task, held, &tasks::CompoundAdmission::new(&core.tasks, 0))
}
pub(crate) fn amend_preflight_in(
    core: &Core,
    limits: &Limits,
    party: u64,
    task: u64,
    held: Option<people::Role>,
    admission: &tasks::CompoundAdmission<'_>,
) -> Result<(), people::Refusal> {
    let row = admission.task(task).ok_or(people::Refusal::Unknown)?;
    let empty = tasks::Amendment {
        wake_mark: None,
        cadence: None,
        tracked: None,
        addressed: None,
        instructions: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        llm: None,
        release: None,
        reason: Box::new([]),
        name: None,
    };
    amendment_admit_in(
        core,
        crate::admission::compound::PartyTask { person: party, role: held, project: row.project, task },
        &empty,
        limits.tasks.depth,
        &limits.tasks,
        admission,
    )?;
    Ok(())
}

pub(super) fn amend(core: &Core, limits: &Limits, party: u64, task: u64, held: Option<people::Role>) -> Admission {
    let Some(row) = core.tasks.task(task) else {
        return Admission::Refused(people::Refusal::Unknown);
    };
    if let Err(why) = amend_preflight(core, limits, party, task, held) {
        return Admission::Refused(why);
    }
    let held = held.expect("amend admission found role");
    let role = core.authority.role(row.project, held.number()).expect("amend admission found role policy");
    let (source, pool) = core.person_pool(row.project, party);
    let credit = amendment_credit(source, row.funder, row.numbers);
    let pool_left =
        pool.budget.saturating_sub(pool.spent.saturating_add(pool.spent_below).saturating_add(pool.reserved));
    let mut given = crate::task_authority(&role.authority);
    given.budget.spend = given.budget.spend.min(pool_left.saturating_add(credit));
    let budget_left = given.budget.spend.saturating_sub(row.authority.budget.spend);
    let policy = core.authority.policy(row.project).expect("role belongs to policy");
    let mut hard = crate::task_authority(&policy.ceiling);
    // Period permission is a fixed preflight, not an editable amount. Existing
    // authority may still narrow; no widening draft is supported here.
    if core.budgets_on() && pool.budget > role.period_spend {
        given = row.authority.clone();
        hard = row.authority.clone();
    }
    let Ok(value) = crate::documents::act_authority(limits, &given) else {
        return Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority });
    };
    let Ok(ceiling) = crate::documents::act_authority(limits, &hard) else {
        return Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority });
    };
    let order = &core.authority.rules().implies;
    if order.len() > limits.documents.implications {
        return Admission::Refused(people::Refusal::Limit { which: people::LimitKind::Authority });
    }
    let mut implications = List::with_capacity(limits.documents.implications);
    for pair in order.entries() {
        implications.push(*pair).expect("complete configured relation fits receiving bound");
    }
    let beyond = match recipient(core, row.project, authority::ProposalKind::Amend) {
        Some(to) => Beyond::Proposed { to },
        None => Beyond::Refused(unproposable()),
    };
    Admission::Bounded {
        within: Bounds::Amend {
            budget_left,
            grants: value.grants.clone(),
            implications,
            authority: Box::new(value),
            ceiling: Box::new(ceiling),
        },
        beyond,
    }
}

fn earliest(left: Option<Wall>, right: Option<Wall>) -> Option<Wall> {
    match left {
        Some(left) => match right {
            Some(right) => Some(left.min(right)),
            None => Some(left),
        },
        None => right,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Creator {
    pub(crate) project: u32,
    pub(crate) person: u64,
    pub(crate) role: people::Role,
}

/// One form has one role, funding pool and set of grants. Reuse the ask's
/// owned delegate and change only the candidate's executor, models and tools.
struct StartSample {
    ask: authority::PersonAsk,
    models: authority::Models,
    tools: authority::Tools,
}

fn sample_start(
    core: &Core,
    creator: Creator,
    executor: tasks::Executor,
    deadline: Option<Wall>,
    tasks_left: u32,
    sample: &mut Option<StartSample>,
) -> bool {
    let Some(executor) = offered_executor(core, executor) else { return false };
    if sample.is_none() {
        let Ok((_, start)) = start_ask(core, creator, Some(executor), 0, deadline, tasks_left) else {
            return false;
        };
        *sample = Some(start);
    }
    let sample = sample.as_mut().expect("a sample holds the common ask");
    let authority::PersonRequest::Create(tasks) = &mut sample.ask.request else {
        unreachable!("a create sample holds one delegate");
    };
    let task = tasks.first_mut().expect("a create sample holds one delegate");
    task.executor = executor;
    task.authority.models = sample.models.run_by(executor);
    task.authority.tools = executor_tools(executor, sample.tools);
    let mut findings = Queue::uncapped();
    let (hard, answer) = judge_start(core, &sample.ask, &mut findings);
    !hard && answer == authority::Answer::Allow
}

/// The full goal judge answers the same ask that supplies the form facts.
#[cfg(test)]
pub(crate) fn create_start(
    core: &Core,
    creator: Creator,
    executor: tasks::Executor,
    budget: u64,
    deadline: Option<Wall>,
    tasks_left: u32,
) -> Result<crate::CreateStart, people::Refusal> {
    // A missing executor is refused after the creator's standing is checked.
    let executor = offered_executor(core, executor);
    let (source, StartSample { ask, .. }) = start_ask(core, creator, executor, budget, deadline, tasks_left)?;
    let mut findings = Queue::uncapped();
    let (hard, answer) = judge_start(core, &ask, &mut findings);
    if hard || answer != authority::Answer::Allow {
        return Err(core.request_refusal(&ask, answer, &mut findings));
    }
    let authority::PersonRequest::Create(tasks) = ask.request else {
        unreachable!("the start ask holds one delegate");
    };
    let [task] = *Box::<[_; 1]>::try_from(tasks).expect("the start ask holds one delegate");
    Ok(crate::CreateStart { source, authority: task.authority })
}

fn offered_executor(core: &Core, executor: tasks::Executor) -> Option<authority::Executor> {
    match executor {
        tasks::Executor::Agent { charter } if core.charter(charter).is_some() => {
            Some(authority::Executor::Charter(charter))
        }
        tasks::Executor::Procedure { connector, code }
            if code != 0
                && (core.config.connectors().contains(&connector)
                    || connector == crate::RECURRING && code == crate::GATHERING) =>
        {
            Some(authority::Executor::Procedure(code))
        }
        tasks::Executor::Agent { .. }
        | tasks::Executor::Job { .. }
        | tasks::Executor::Person(_)
        | tasks::Executor::Procedure { .. } => None,
    }
}

fn executor_tools(executor: authority::Executor, tools: authority::Tools) -> authority::Tools {
    match executor {
        authority::Executor::Procedure(_) => authority::Tools(0),
        authority::Executor::Charter(_) | authority::Executor::Job(_) | authority::Executor::Role(_) => tools,
    }
}

fn start_ask(
    core: &Core,
    creator: Creator,
    executor: Option<authority::Executor>,
    budget: u64,
    deadline: Option<Wall>,
    tasks_left: u32,
) -> Result<(tasks::Funder, StartSample), people::Refusal> {
    let Creator { project, person, role } = creator;
    standing::role(core, project, Some(role), super::Act::Amend)?;
    if !core.authority.escalations_held(project, role.number()) {
        return Err(people::Refusal::NoEscalationHolder);
    }
    let Some(policy) = core.authority.policy(project) else { return Err(people::Refusal::Unknown) };
    let Some(role_policy) = core.authority.role(project, role.number()) else {
        return Err(people::Refusal::Role { held: Some(role) });
    };
    if !role_policy.requests.allows(authority::RequestKind::Create) {
        return Err(people::Refusal::Role { held: Some(role) });
    }
    let executor = executor.ok_or(people::Refusal::NotOffered)?;
    let period_cap = policy.period_spend.min(core.authority.rules().period_spend);
    if core.budgets_on() && budget > period_cap {
        return Err(people::Refusal::Authority {
            proposable: None,
            lacking: people::Lack::Budget { needs: budget, left: period_cap },
        });
    }
    let mut given = core.creating_authority(project, person, role, tasks_left);
    given.budget.spend = budget;
    given.budget.deadline = deadline;
    let models = given.models;
    let tools = given.tools;
    given.models = models.run_by(executor);
    given.tools = executor_tools(executor, tools);
    let (source, numbers) = core.person_pool(project, person);
    let ask = authority::PersonAsk {
        project,
        role: role.number(),
        pool: translate::authority_numbers(numbers),
        tasks_left,
        request: authority::PersonRequest::Create(Box::new([authority::Delegate {
            executor,
            authority: given,
            symbolic: Box::new([]),
        }])),
    };
    Ok((source, StartSample { ask, models, tools }))
}

fn judge_start(
    core: &Core,
    ask: &authority::PersonAsk,
    findings: &mut Queue<authority::Finding>,
) -> (bool, authority::Answer) {
    let authority::PersonRequest::Create(tasks) = &ask.request else {
        unreachable!("the start ask holds one delegate");
    };
    let task = tasks.first().expect("the start ask holds one delegate");
    let policy = core.authority.policy(ask.project).expect("the start ask has a policy");
    let hard = !core.authority.admits(&task.authority, &policy.ceiling);
    let checked = authority::check_request(&core.authority, ask, findings);
    (hard, checked.answer)
}

/// The amendment's one full judge, used for admission and form standing.
pub(crate) fn amendment_admit(
    core: &Core,
    party: crate::admission::compound::PartyTask,
    amendment: &tasks::Amendment,
    depth: u32,
    limits: &tasks::Limits,
) -> Result<bool, people::Refusal> {
    amendment_admit_in(core, party, amendment, depth, limits, &tasks::CompoundAdmission::new(&core.tasks, 0))
}
pub(crate) fn amendment_admit_in(
    core: &Core,
    party: crate::admission::compound::PartyTask,
    amendment: &tasks::Amendment,
    depth: u32,
    limits: &tasks::Limits,
    admission: &tasks::CompoundAdmission<'_>,
) -> Result<bool, people::Refusal> {
    amendment_admit_places_in(core, party, amendment, depth, limits, admission, &[])
}

pub(crate) fn amendment_admit_with_places(
    core: &Core,
    party: crate::admission::compound::PartyTask,
    amendment: &tasks::Amendment,
    depth: u32,
    limits: &tasks::Limits,
    places: &[tasks::DependencyPlace],
) -> Result<bool, people::Refusal> {
    amendment_admit_places_in(
        core,
        party,
        amendment,
        depth,
        limits,
        &tasks::CompoundAdmission::new(&core.tasks, 0),
        places,
    )
}

pub(crate) fn amendment_admit_places_in(
    core: &Core,
    party: crate::admission::compound::PartyTask,
    amendment: &tasks::Amendment,
    depth: u32,
    limits: &tasks::Limits,
    admission: &tasks::CompoundAdmission<'_>,
    places: &[tasks::DependencyPlace],
) -> Result<bool, people::Refusal> {
    let crate::admission::compound::PartyTask { person, project, role, task } = party;
    standing::role(core, project, role, super::Act::Amend)?;
    if amendment.tracked.is_some() {
        standing::role(core, project, role, super::Act::Reorder)?;
    }
    let Some(context) = admission.task(task) else { return Err(people::Refusal::Unknown) };
    let Some(role) = role else { return Err(people::Refusal::Role { held: None }) };
    let standing = Core::person_tree(person, task, depth, admission);
    if context.project != project || !core.reaches_project(role, project) && !standing {
        return Err(people::Refusal::Unknown);
    }
    let Some(role_policy) = core.authority.role(project, role.number()) else {
        return Err(people::Refusal::Role { held: Some(role) });
    };
    if !role_policy.requests.allows(authority::RequestKind::Amend) && !standing {
        return Err(people::Refusal::Role { held: Some(role) });
    }
    if let Some(name) = &amendment.name {
        amendment_name(person, context.requester, name)?;
    }
    if let Some(dependencies) = &amendment.dependencies {
        amendment_dependencies(core, party, context.dependencies, dependencies, depth, admission, places)?;
    }
    let row = &context;
    if let Some(cadence) = amendment.cadence
        && !cadence.fits(row.flags.ended_by)
    {
        return Err(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Cadence });
    }
    if core.amendment_person(amendment).is_err() {
        return Err(people::Refusal::Unknown);
    }
    if let Err(why) = admission.address_admit(task, &amendment.addressed) {
        return Err(crate::routing::refusals::permanent_task_refusal(core, Some(task), why));
    }
    if let Err(why) = tasks::instruction_admit(limits, row.executor, &amendment.instructions) {
        return Err(crate::routing::refusals::permanent_task_refusal(core, Some(task), why));
    }
    if let Err(why) = crate::runs::account_preference::executor(row.executor, amendment.llm.as_ref()) {
        return Err(core.account_refusal(why));
    }
    if let Some(choice) = &amendment.llm
        && choice.account.is_some()
    {
        let payer = admission
            .payer(task)
            .ok_or(people::Refusal::Authority { lacking: people::Lack::Funding, proposable: None })?;
        if let Err(why) = core.account_preference(Some(choice), payer, row.project, row.kept_account) {
            return Err(core.account_refusal(why));
        }
    }
    let Some(after) = &amendment.authority else { return Ok(false) };
    if !tasks::valid_authority(limits, after) {
        return Err(people::Refusal::Limit { which: people::LimitKind::Authority });
    }
    let before = translate::tasks_authority(context.authority);
    let after = translate::tasks_authority(after);
    let implies = &core.authority.rules().implies;
    let stop_run = !authority::at_most(&before, &after, implies);
    if authority::at_most(&after, &before, implies) {
        return Ok(stop_run);
    }
    let (pool, unopened) = core.person_pool(project, person);
    let numbers = admission.funding(pool).unwrap_or(unopened);
    let credit = amendment_credit(pool, context.funder, context.numbers);
    let mut findings = Queue::uncapped();
    let ask = authority::PersonAsk {
        project,
        role: role.number(),
        pool: translate::authority_numbers(numbers),
        tasks_left: role_policy.authority.delegation.tasks,
        request: authority::PersonRequest::Amend { authority: after, credit },
    };
    let checked = authority::check_request_with_standing(&core.authority, &ask, standing, &mut findings);
    match checked.answer {
        authority::Answer::Allow => Ok(stop_run),
        authority::Answer::Propose if amendment.name.is_some() => Err(people::Refusal::NotOffered),
        authority::Answer::Propose => Err(core.request_refusal(&ask, checked.answer, &mut findings)),
        authority::Answer::Wait | authority::Answer::Refuse => {
            Err(core.request_refusal(&ask, checked.answer, &mut findings))
        }
    }
}

fn amendment_name(person: u64, requester: tasks::Party, name: &[u8]) -> Result<(), people::Refusal> {
    match requester {
        tasks::Party::Person(requester) => {
            if person != requester {
                return Err(people::Refusal::NotRequester { person: requester });
            }
        }
        tasks::Party::Task(_) | tasks::Party::Deployment { .. } => return Err(people::Refusal::NotOffered),
    }
    match jig_domain_contract::ops::task_name_rule(name) {
        Ok(Some(rule)) => Err(people::Refusal::NotWellFormed { at: 0, why: people::Malformed::Name(rule) }),
        Ok(None) => Ok(()),
        Err(_) => Err(people::Refusal::Limit { which: people::LimitKind::Words }),
    }
}

/// What a widening already holds, under the funding rule (domain/authority-budgets.md, 1).
fn amendment_credit(source: tasks::Funder, funder: tasks::Funder, numbers: tasks::Numbers) -> u64 {
    if source == funder { numbers.budget } else { numbers.spent.saturating_add(numbers.spent_below) }
}

/// The same static absence of accepting authority is reported before a draft
/// is sent and when its admission would otherwise make a party proposal.
fn unproposable() -> people::Refusal {
    people::Refusal::Authority { lacking: people::Lack::Approver, proposable: Some(people::Accepter::Nobody) }
}

/// Only a newly admitted proposal needs an accepting policy role (domain/tasks/proposals.md).
pub(crate) fn proposal_has_recipient(core: &Core, holder: tasks::ProposalHolder) -> bool {
    let (project, kind) = match holder {
        tasks::ProposalHolder::Policy { project, kind } => (project, kind),
        tasks::ProposalHolder::Task(_) | tasks::ProposalHolder::Person(_) => return true,
    };
    let kind = match kind {
        tasks::ProposalKind::Settings => {
            return match core.people.project_members(0) {
                Some(holdings) => {
                    for holding in holdings {
                        if holding.role == people::Role::Owner {
                            return true;
                        }
                    }
                    false
                }
                None => false,
            };
        }
        tasks::ProposalKind::Batch => authority::ProposalKind::Batch,
        tasks::ProposalKind::Effect => authority::ProposalKind::Effect,
        tasks::ProposalKind::Amend => authority::ProposalKind::Amend,
        tasks::ProposalKind::Widen => authority::ProposalKind::Widen,
        tasks::ProposalKind::Release => authority::ProposalKind::Escalation,
    };
    recipient(core, project, kind).is_some()
}

/// Live names use staged reach; ended names use only their loaded place and root.
fn amendment_dependencies(
    core: &Core,
    party: crate::admission::compound::PartyTask,
    existing: &[u64],
    dependencies: &[u64],
    depth: u32,
    admission: &tasks::CompoundAdmission<'_>,
    places: &[tasks::DependencyPlace],
) -> Result<(), people::Refusal> {
    let crate::admission::compound::PartyTask { person, project, role, .. } = party;
    let Some(role) = role else { return Err(people::Refusal::Role { held: None }) };
    for dependency in dependencies {
        if existing.contains(dependency) {
            continue;
        }
        if admission.task(*dependency).is_some() {
            if !core.reaches(crate::admission::compound::PartyTask { task: *dependency, ..party }, depth, admission) {
                return Err(people::Refusal::Unknown);
            }
            continue;
        }
        for row in places {
            if row.number != *dependency {
                continue;
            }
            let mut reached = row.project == project
                && (core.reaches_project(role, project)
                    || row.requester == tasks::Party::Person(person)
                    || Core::person_tree(person, row.root, depth, admission));
            if row.project == project && !reached {
                for root in places {
                    if root.number == row.root
                        && root.project == project
                        && root.requester == tasks::Party::Person(person)
                    {
                        reached = true;
                        break;
                    }
                }
            }
            if !reached {
                return Err(people::Refusal::Unknown);
            }
            break;
        }
    }
    Ok(())
}
