//! Proposal and escalation choices use their current waiting holder.
use crate::{
    Core, Limits,
    acts::{Act, Decision},
    documents,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;

#[expect(clippy::too_many_lines, reason = "both origin families share the exhaustive closed decision vocabulary")]
pub(crate) fn proposal(
    core: &Core,
    limits: &Limits,
    party: u64,
    act: Act,
    proposer: documents::Proposer,
    number: u64,
    decision: skein_lib::Wall,
) -> Result<(), people::Refusal> {
    match proposer {
        documents::Proposer::Party(person) => {
            let row = core.tasks.person_proposal(person, number).ok_or(people::Refusal::Unknown)?;
            if act == Act::Withdraw {
                return match row.state {
                    tasks::PersonProposalState::Pending { .. } if person == party => Ok(()),
                    tasks::PersonProposalState::Pending { .. }
                    | tasks::PersonProposalState::SettingsAccepted { .. }
                    | tasks::PersonProposalState::Accepted { .. }
                    | tasks::PersonProposalState::Rejected { .. }
                    | tasks::PersonProposalState::Withdrawn { .. } => Err(people::Refusal::NotOffered),
                };
            }
            let role = core.people.role(party, row.project);
            core.goal_standing(&row, row.project, role)?;
            match &row.state {
                tasks::PersonProposalState::Pending { .. } => {}
                tasks::PersonProposalState::SettingsAccepted { .. }
                | tasks::PersonProposalState::Accepted { .. }
                | tasks::PersonProposalState::Rejected { .. }
                | tasks::PersonProposalState::Withdrawn { .. } => {
                    return Err(people::Refusal::Unknown);
                }
            }
            match act.decision() {
                Some(Decision::Accept) => {
                    if row.action.is_settings() {
                        return Ok(());
                    }
                    if let tasks::PersonAction::Batch(_) = &row.action
                        && core.effects.projections().len() >= limits.tasks.tasks
                    {
                        return Err(people::Refusal::Limit { which: people::LimitKind::LiveTasks });
                    }
                    core.goal_accept_allowed(
                        limits,
                        &row,
                        row.project,
                        party,
                        role.expect("standing found role"),
                        limits.tasks.tree_tasks,
                        decision,
                    )?;
                    Ok(())
                }
                Some(Decision::Reject) => Ok(()),
                Some(Decision::PassUp) => Err(people::Refusal::NoFurther),
                None | Some(Decision::Release | Decision::LeaveHeld) => Err(people::Refusal::NotOffered),
            }
        }
        documents::Proposer::Task(task) => {
            let row = core.tasks.proposal(task, number).ok_or(people::Refusal::Unknown)?;
            let role = core.people.role(party, row.project);
            let current = match row.state {
                tasks::ProposalState::Pending { holder, .. } => holder,
                tasks::ProposalState::Accepted { .. }
                | tasks::ProposalState::Rejected { .. }
                | tasks::ProposalState::Withdrawn => return Err(people::Refusal::Unknown),
            };
            if let tasks::ProposalAction::Settings { .. } = row.action {
                if core.people.role(party, people::DEPLOYMENT) != Some(people::Role::Owner) {
                    return Err(people::Refusal::NotWaiting);
                }
                return match act.decision() {
                    Some(Decision::Accept | Decision::Reject) => Ok(()),
                    Some(Decision::PassUp) => Err(people::Refusal::NoFurther),
                    None | Some(Decision::Release | Decision::LeaveHeld) => Err(people::Refusal::NotOffered),
                };
            }
            let (_, kind) = Core::proposal_kind(&row.action);
            let kind = kind.expect("ordinary proposal authority kind");
            let waiting = match current {
                tasks::ProposalHolder::Person(holder) => holder == party,
                tasks::ProposalHolder::Policy { project, .. } => {
                    project == row.project && core.proposal_policy_standing(party, row.project, kind)
                }
                tasks::ProposalHolder::Task(_) => false,
            };
            if !waiting || role.is_none() {
                return Err(people::Refusal::NotWaiting);
            }
            match act.decision() {
                Some(Decision::Accept) => {
                    if let tasks::ProposalAction::ReleasePlaced { hold, .. } = row.action {
                        return core
                            .party_hold_admit(party, core.tasks.placed_hold(hold).ok_or(people::Refusal::Unknown)?);
                    }
                    if let tasks::ProposalAction::Amend { task, amendment, .. } = &row.action
                        && amendment.release.is_some()
                        && let Some(hold) = core.tasks.placed_on(*task)
                    {
                        core.party_hold_admit(party, hold)?;
                    }
                    let creator = if row.as_holder { tasks::Party::Person(party) } else { tasks::Party::Task(task) };
                    if let Err(problem) = core.check_proposal_recipes(limits, creator, &row.action) {
                        return Err(if problem.why == tasks::Refusal::Executor {
                            people::Refusal::NotOffered
                        } else {
                            people::Refusal::Recipe { words: problem.words() }
                        });
                    }
                    let role = role.expect("standing found role");
                    let given = core.resolve_proposal_budget(&row.action, row.as_holder, party, role)?;
                    let action = match core.proposal_action_for_check(limits, creator, &row.action, decision, given) {
                        Ok(action) => action,
                        Err(tasks::Refusal::Executor) => return Err(people::Refusal::NotOffered),
                        Err(_) => {
                            return Err(people::Refusal::Authority { proposable: None, lacking: people::Lack::Shape });
                        }
                    };
                    core.proposal_person_admit(party, row.project, role, action, limits.tasks.tree_tasks)
                }
                Some(Decision::Reject) => Ok(()),
                Some(Decision::PassUp) if crate::admission::proposals::placed_release(&row.action) => {
                    Err(people::Refusal::NoFurther)
                }
                Some(Decision::PassUp) => match current {
                    tasks::ProposalHolder::Person(_) => Ok(()),
                    tasks::ProposalHolder::Policy { .. } => Err(people::Refusal::NoFurther),
                    tasks::ProposalHolder::Task(_) => unreachable!("party standing checked"),
                },
                None | Some(Decision::Release | Decision::LeaveHeld) => Err(people::Refusal::NotOffered),
            }
        }
    }
}

pub(crate) fn escalation(
    core: &Core,
    limits: &Limits,
    party: u64,
    act: Act,
    number: u64,
) -> Result<(), people::Refusal> {
    let context = core.tasks.escalation(number).ok_or(people::Refusal::Unknown)?;
    let role = core.people.role(party, context.project);
    if !core.escalation_visible(&context, party, role) {
        return Err(people::Refusal::Unknown);
    }
    match context.escalation {
        tasks::Escalation::Waiting { .. } => {}
        tasks::Escalation::Unheld { .. } | tasks::Escalation::Routing { .. } | tasks::Escalation::Rejected { .. } => {
            return Err(people::Refusal::NotWaiting);
        }
    }
    if !Core::escalation_standing(&context, party, role) {
        return Err(people::Refusal::NotWaiting);
    }
    match act.decision() {
        Some(Decision::Release) => {
            if !core.escalation_covers(limits, &context, party, role) {
                return Err(people::Refusal::Role { held: role });
            }
            core.escalation_release_allowed(&context, party, role, limits.tasks.tree_tasks)
        }
        Some(Decision::LeaveHeld) => Ok(()),
        Some(Decision::PassUp) => {
            if core.escalation_fallback(context.project).is_some() {
                Ok(())
            } else {
                Err(people::Refusal::NoFurther)
            }
        }
        None | Some(Decision::Accept | Decision::Reject) => Err(people::Refusal::NotOffered),
    }
}
