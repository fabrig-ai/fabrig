//! Explicit party proposals and withdrawals (domain/people/acts.md, section 1).
use crate::loads::point::{self, Point};
use crate::{
    Core, GoalRoute, Limits,
    routing::{
        Work,
        party::{create, dispatch::Routed, inputs as party_inputs},
        refusals::pool_refused,
    },
};
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

pub(crate) fn propose_request(
    core: &mut Core,
    env: &Env<Limits>,
    routed: &mut Routed,
    mut creation: create::Creation,
    reason: Box<[u8]>,
) {
    let request = creation.request;
    let result = check(core, env, &mut creation);
    match result {
        Ok((members, to)) => party_inputs::begin(
            core,
            env,
            routed,
            party_inputs::Inputs {
                by: crate::routing::CreationBy::Person,
                beneath: None,
                person: creation.person,
                project: creation.project,
                role: creation.role,
                symbols: create::symbols(&creation.batch),
                members,
                executors: Box::new([]),
                given: None,
                proposal: Some((reason, to)),
                ids: Box::new([]),
                at: 0,
                row: None,
                stubs: List::with_capacity(0),
            },
            request,
        ),
        Err(why) => pool_refused(&mut routed.work, request, why),
    }
}
fn check(
    core: &mut Core,
    env: &Env<Limits>,
    creation: &mut create::Creation,
) -> Result<(Box<[tasks::New]>, u32), people::Refusal> {
    let role = core
        .authority
        .role(creation.project, creation.role.number())
        .ok_or(people::Refusal::Role { held: Some(creation.role) })?;
    if !role.requests.allows(authority::RequestKind::Create) {
        return Err(people::Refusal::Role { held: Some(creation.role) });
    }
    for (at, member) in creation.batch.iter().enumerate() {
        match member.budget {
            people::Budget::AsAllowed { .. } => {
                return Err(people::Refusal::NotWellFormed {
                    at: u32::try_from(at).expect("bounded batch"),
                    why: people::Malformed::ProposedAsAllowed,
                });
            }
            people::Budget::Named => {}
        }
    }
    let create::Checked { members, .. } = create::checked(core, env, creation, true)?;
    let Some(crate::acts::Recipient::Roles { roles, .. }) =
        crate::acts::bounds::recipient(core, creation.project, authority::ProposalKind::Batch)
    else {
        return Err(nobody(people::Lack::Approver));
    };
    let mut to = *roles.get(0).expect("nonempty recipient roles");
    for &role in &roles {
        to = to.min(role);
    }
    Ok((members, to))
}
pub(crate) fn allowed(core: &Core, project: u32, batch: Box<[authority::Delegate]>) -> Result<(), people::Refusal> {
    allowed_action(core, project, &authority::Action::Batch(batch))
}
fn allowed_action(core: &Core, project: u32, action: &authority::Action) -> Result<(), people::Refusal> {
    policy_proposal_allowed(&core.authority, project, action)
}

/// The policy and deployment preflight shared by party proposals and settings tests.
/// See `domain/authority.md`, 9: what may be proposed.
pub fn policy_proposal_allowed(
    domain: &authority::Domain,
    project: u32,
    action: &authority::Action,
) -> Result<(), people::Refusal> {
    let needs = authority::needs(action).ok_or(people::Refusal::Limit { which: people::LimitKind::Arithmetic })?;
    let policy = domain.policy(project).ok_or(people::Refusal::Unknown)?;
    let rules = domain.rules();
    let cap = policy.period_spend.min(rules.period_spend);
    if domain.budgets() == jig_domain_contract::settings::Budgets::On && needs.budget.spend > cap {
        return Err(nobody(people::Lack::Budget { needs: needs.budget.spend, left: cap }));
    }

    if !domain.admits(&needs, &policy.ceiling) || !domain.admits(&needs, &rules.ceiling) {
        return Err(nobody(people::Lack::Shape));
    }
    Ok(())
}
fn nobody(lacking: people::Lack) -> people::Refusal {
    people::Refusal::Authority { lacking, proposable: Some(people::Accepter::Nobody) }
}
pub(crate) struct Proposal {
    pub request: Token,
    pub person: u64,
    pub reason: Box<[u8]>,
    pub to: u32,
    pub batch: Box<[tasks::New]>,
    pub stubs: Box<[tasks::Stub]>,
}
pub(crate) fn keep(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, value: Proposal) {
    let Proposal { request, person, reason, to, batch, stubs } = value;
    let Some(number) = crate::fresh(&mut core.counters, crate::Family::Message) else {
        pool_refused(work, request, people::Refusal::Limit { which: people::LimitKind::Arithmetic });
        return;
    };
    let project = batch.first().expect("nonempty proposed batch").project;
    let request = core.flights.fly_goal(request, GoalRoute::Offering { proposal: number, to, stubs });
    work.push(Work::Tasks(tasks::Event::ProposePerson {
        reply_to: ReplyTo::new(request),
        proposal: tasks::PersonProposal {
            number,
            proposer: person,
            project,
            action: tasks::PersonAction::Batch(batch),
            reason,
            state: tasks::PersonProposalState::Pending { since: env.wall },
        },
    }));
}
pub(crate) struct Withdrawal {
    pub request: Token,
    pub person: u64,
    pub project: u32,
    pub proposal: u64,
}
pub(crate) fn withdraw_request(core: &mut Core, limits: &Limits, routed: &mut Routed, value: Withdrawal) {
    let Withdrawal { request, person, project, proposal } = value;
    if let Some(row) = core.tasks.person_proposal(person, proposal) {
        if row.project != project {
            pool_refused(&mut routed.work, request, people::Refusal::Unknown);
            return;
        }
        let request =
            core.flights.fly_goal(request, GoalRoute::Withdrawing { proposer: person, proposal, moved: None });
        routed.work.push(Work::Tasks(tasks::Event::WithdrawPersonProposal {
            reply_to: Some(ReplyTo::new(request)),
            proposer: person,
            proposal,
        }));
    } else {
        let party = super::dispatch::Party { request, person, project, role: None };
        point::party(
            core,
            limits,
            routed,
            request,
            Point::ProposalDecision { party, proposer: people::Proposer::Party(person), proposal },
        );
    }
}

pub(crate) struct Edit {
    pub request: Token,
    pub person: u64,
    pub project: u32,
    pub role: Option<people::Role>,
    pub task: u64,
    pub revision: u64,
    pub amendment: people::Amendment,
    pub reason: Box<[u8]>,
}
pub(crate) fn amend_request(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, value: Edit) {
    let request = value.request;
    if let Err(why) = offer_amendment(core, env, work, value) {
        pool_refused(work, request, why);
    }
}
fn offer_amendment(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    value: Edit,
) -> Result<(), people::Refusal> {
    let Edit { request, person, project, role, task, revision, amendment, reason } = value;
    if amendment.name.is_some() {
        return Err(people::Refusal::NotOffered);
    }
    let amendment = crate::admission::amendments::translate(amendment, core.kept_models(task), &env.limits.tasks)
        .ok_or(people::Refusal::Limit { which: people::LimitKind::Words })?;
    match core.amend_admit(
        crate::admission::compound::PartyTask { person, project, role, task },
        &amendment,
        env.limits.tasks.depth,
        &env.limits.tasks,
    ) {
        Ok(_) | Err(people::Refusal::Authority { proposable: Some(people::Accepter::Role(_)), .. }) => {}
        Err(why) => return Err(why),
    }
    core.party_amend_revision(task, revision, &amendment)?;
    let row = core.tasks.task(task).ok_or(people::Refusal::Unknown)?;
    let action = authority::Action::Amend(crate::translate::tasks_authority(
        amendment.authority.as_ref().unwrap_or(&row.authority),
    ));
    allowed_action(core, project, &action)?;
    let Some(crate::acts::Recipient::Roles { roles, .. }) =
        crate::acts::bounds::recipient(core, project, authority::ProposalKind::Amend)
    else {
        return Err(nobody(people::Lack::Approver));
    };
    let to = *roles.iter().min().expect("nonempty recipient roles");
    let number = crate::fresh(&mut core.counters, crate::Family::Message)
        .ok_or(people::Refusal::Limit { which: people::LimitKind::Arithmetic })?;
    let request = core.flights.fly_goal(request, GoalRoute::Offering { proposal: number, to, stubs: Box::new([]) });
    work.push(Work::Tasks(tasks::Event::ProposePerson {
        reply_to: ReplyTo::new(request),
        proposal: tasks::PersonProposal {
            number,
            proposer: person,
            project,
            action: tasks::PersonAction::Amend { task, revision, amendment: Box::new(amendment) },
            reason,
            state: tasks::PersonProposalState::Pending { since: env.wall },
        },
    }));
    Ok(())
}
