//! Core-owned proposal action checks and nearest-holder routing
//! (domain/engine/vocabulary.md, 1.4; domain/tasks/proposals.md).

use super::proposal_budget;
use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Queue, Wall};

use crate::{Core, Limits, ProposalDecisionRecord, translate};

fn kind(action: &tasks::ProposalAction) -> (tasks::ProposalKind, Option<authority::ProposalKind>) {
    match action {
        tasks::ProposalAction::Settings { .. } => (tasks::ProposalKind::Settings, None),
        tasks::ProposalAction::Batch(_) => (tasks::ProposalKind::Batch, Some(authority::ProposalKind::Batch)),
        tasks::ProposalAction::Effect { .. } | tasks::ProposalAction::ProcedureEffect { .. } => {
            (tasks::ProposalKind::Effect, Some(authority::ProposalKind::Effect))
        }
        tasks::ProposalAction::Amend { .. } => (tasks::ProposalKind::Amend, Some(authority::ProposalKind::Amend)),
        tasks::ProposalAction::Widen { .. } => (tasks::ProposalKind::Widen, Some(authority::ProposalKind::Widen)),
        tasks::ProposalAction::ReleasePlaced { .. } | tasks::ProposalAction::Release { .. } => {
            (tasks::ProposalKind::Release, Some(authority::ProposalKind::Escalation))
        }
    }
}

fn action_for_check(
    core: &Core,
    action: &tasks::ProposalAction,
    decision: Wall,
    bindings: &[Option<tasks::CharterBinding>],
    given: Option<people::Given>,
) -> Option<authority::Action> {
    match action {
        tasks::ProposalAction::Settings { .. } => None,
        tasks::ProposalAction::Batch(batch) => {
            let mut members = List::with_capacity(u32::try_from(batch.len()).expect("bounded proposed batch"));
            for (at, member) in batch.iter().enumerate() {
                let executor = match tasks::bound_executor(member.executor, bindings, at) {
                    tasks::Executor::Agent { charter } => authority::Executor::Charter(charter),
                    tasks::Executor::Procedure { code, .. } => authority::Executor::Procedure(code),
                    tasks::Executor::Job { .. } | tasks::Executor::Person(_) => return None,
                };
                let mut authority = super::deadlines::authority(&member.authority, member.deadline, decision);
                if let Some(given) = given
                    && member.number == given.task
                {
                    authority.budget.spend = given.amount;
                }
                members
                    .push(authority::Delegate { executor, authority, symbolic: Box::new([]) })
                    .expect("bounded proposed batch");
            }
            Some(authority::Action::Batch(members.into_boxed()))
        }
        // Tasks keeps a generic authority carrier; the connector supplies the
        // fresh pinned effect again when the holder accepts it.
        tasks::ProposalAction::Effect { authority, .. }
        | tasks::ProposalAction::ProcedureEffect { authority, .. }
        | tasks::ProposalAction::Widen { authority, .. } => {
            Some(authority::Action::Widen(translate::tasks_authority(authority)))
        }
        tasks::ProposalAction::Amend { task, amendment, .. } => Some(authority::Action::Amend(
            translate::tasks_authority(amendment.authority.as_ref().unwrap_or(&core.tasks.task(*task)?.authority)),
        )),
        tasks::ProposalAction::ReleasePlaced { .. } | tasks::ProposalAction::Release { .. } => {
            Some(authority::Action::Escalate { release: None })
        }
    }
}

fn covers_task(core: &Core, needed: &authority::Authority, ancestor: u64, distance: u32, project: u32) -> bool {
    let Some(holder) = core.tasks.delegation(ancestor) else { return false };
    holder.project == project
        && holder.deciding
        && authority::covers(
            &core.authority,
            needed,
            &authority::Holder::Task {
                project,
                authority: translate::tasks_authority(&holder.authority),
                numbers: translate::authority_numbers(holder.numbers),
                tasks_left: holder.tasks_left,
            },
            distance,
        )
}

fn distance(core: &Core, limits: &Limits, proposer: u64, holder: u64) -> Option<u32> {
    let mut next = core.tasks.delegation(proposer)?.requester;
    for depth in 1..=limits.tasks.depth.saturating_add(1) {
        match next {
            tasks::Party::Task(task) if task == holder => return Some(depth),
            tasks::Party::Task(task) => next = core.tasks.task(task)?.requester,
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => return None,
        }
    }
    None
}

fn covers_person(
    core: &Core,
    bounds: (u32, u32),
    needed: &authority::Authority,
    person: u64,
    project: u32,
    kind: authority::ProposalKind,
) -> bool {
    let Some(role) = core.people.role(person, project) else { return false };
    let funder = tasks::Funder::Pool { project, person, period: core.period(project) };
    let numbers = match core.tasks.funding(funder) {
        Some(pool) => pool.numbers,
        None => tasks::Numbers { budget: core.pool_budget(project, person), spent: 0, spent_below: 0, reserved: 0 },
    };
    authority::covers(
        &core.authority,
        needed,
        &authority::Holder::Person {
            project,
            role: role.number(),
            proposal: kind,
            pool: translate::authority_numbers(numbers),
            tasks_left: bounds.1,
        },
        0,
    )
}

/// Select the nearest live covering ancestor, then the root requester, then
/// the policy's eligible people. `after` skips holders through one pass/stall.
fn holder(
    core: &Core,
    bounds: (u32, u32),
    proposer: u64,
    action: &tasks::ProposalAction,
    as_holder: bool,
    after: Option<tasks::ProposalHolder>,
    decision: Wall,
) -> Option<tasks::ProposalHolder> {
    if let tasks::ProposalAction::Settings { .. } = action {
        return if after.is_none() {
            Some(tasks::ProposalHolder::Policy { project: people::DEPLOYMENT, kind: tasks::ProposalKind::Settings })
        } else {
            None
        };
    }
    if let tasks::ProposalAction::ReleasePlaced { hold, .. } = action {
        if after.is_some() {
            return None;
        }
        return Some(match core.tasks.placed_hold(*hold)?.owner {
            tasks::Owner::Party { person } => tasks::ProposalHolder::Person(person),
            tasks::Owner::Task { task } => tasks::ProposalHolder::Task(task),
        });
    }
    if let Some(tasks::ProposalHolder::Policy { .. }) = after {
        return None;
    }
    let context = core.tasks.delegation(proposer)?;
    let mut needed = core.proposal_admit_action(context.project, action, decision).ok()?;
    let gathering = proposal_budget::root(action, as_holder).is_some();
    let (kind, policy_kind) = kind(action);
    let policy_kind = policy_kind?;
    let policy = tasks::ProposalHolder::Policy { project: context.project, kind };
    let mut next = context.requester;
    let mut passed = after.is_none();
    let mut requester = None;
    for distance in 1..=bounds.0.saturating_add(1) {
        match next {
            tasks::Party::Task(task) => {
                let holder = tasks::ProposalHolder::Task(task);
                if passed && !gathering && covers_task(core, &needed, task, distance, context.project) {
                    return Some(holder);
                }
                if after == Some(holder) {
                    passed = true;
                }
                // Coverage needs delegation room; following the requester only needs the row.
                let Some(row) = core.tasks.task(task) else {
                    let Some(root) = core.tasks.root(proposer) else { return Some(policy) };
                    let Some(root) = core.tasks.task(root) else { return Some(policy) };
                    requester = Some(root.requester);
                    break;
                };
                next = row.requester;
            }
            tasks::Party::Person(_) | tasks::Party::Deployment { .. } => {
                requester = Some(next);
                break;
            }
        }
    }
    let requester = requester?;
    if passed && let tasks::Party::Person(person) = requester {
        let funded = if gathering {
            let mut funded = false;
            if let Some(role) = core.people.role(person, context.project)
                && core.authority.escalations_held(context.project, role.number())
                && let Ok(Some(given)) = core.resolve_proposal_budget(action, as_holder, person, role)
            {
                needed.budget.spend = given.amount;
                funded = true;
            }
            funded
        } else {
            true
        };
        if funded && covers_person(core, bounds, &needed, person, context.project, policy_kind) {
            return Some(tasks::ProposalHolder::Person(person));
        }
    }
    Some(policy)
}

impl Core {
    /// Check the accepting party's request and return the authority finding as facts.
    pub(crate) fn proposal_person_admit(
        &self,
        person: u64,
        project: u32,
        role: people::Role,
        action: authority::Action,
        tasks_left: u32,
    ) -> Result<(), people::Refusal> {
        let (_, pool) = self.person_pool(project, person);
        let ask = authority::PersonAsk {
            project,
            role: role.number(),
            pool: translate::authority_numbers(pool),
            tasks_left,
            request: authority::PersonRequest::Accept(action),
        };
        let mut findings = Queue::uncapped();
        let checked = authority::check_request(&self.authority, &ask, &mut findings);
        if checked.answer == authority::Answer::Allow {
            Ok(())
        } else {
            Err(self.request_refusal(&ask, checked.answer, &mut findings))
        }
    }

    /// Check a task's proposed action against both project and deployment ceilings.
    pub fn proposal_admit_action(
        &self,
        project: u32,
        action: &tasks::ProposalAction,
        decision: Wall,
    ) -> Result<authority::Authority, tasks::Refusal> {
        let Some(checked) = action_for_check(self, action, decision, &[], None) else {
            return Err(tasks::Refusal::Executor);
        };
        self.admit_checked_proposal(project, action, &checked)
    }

    fn admit_checked_proposal(
        &self,
        project: u32,
        action: &tasks::ProposalAction,
        checked: &authority::Action,
    ) -> Result<authority::Authority, tasks::Refusal> {
        if let tasks::ProposalAction::Amend { amendment, .. } = action {
            self.amendment_person(amendment)?;
        }
        if let tasks::ProposalAction::Batch(batch) = action
            && let Err(problem) = self.batch_people(batch)
        {
            return Err(problem.why);
        }
        self.proposed_action_accounts(action)?;
        let Some(needed) = authority::needs(checked) else { return Err(tasks::Refusal::AuthorityShape) };
        let Some(policy) = self.authority.policy(project) else { return Err(tasks::Refusal::Project) };
        if !self.authority.admits(&needed, &policy.ceiling)
            || !self.authority.admits(&needed, &self.authority.rules().ceiling)
        {
            return Err(tasks::Refusal::AuthorityShape);
        }
        Ok(needed)
    }

    /// Check that a task holder can fund the action it accepted.
    pub fn proposal_accept_allowed(
        &self,
        limits: &Limits,
        proposer: u64,
        holder: u64,
        project: u32,
        action: &tasks::ProposalAction,
        decision: Wall,
    ) -> Result<(), tasks::Refusal> {
        if let tasks::ProposalAction::ReleasePlaced { hold, .. } = action {
            return if self.tasks.may_lift(*hold, tasks::Party::Task(holder), false) {
                Ok(())
            } else {
                Err(tasks::Refusal::HoldOwner { hold: *hold })
            };
        }
        let checked = self.proposal_action_for_check(limits, tasks::Party::Task(proposer), action, decision, None)?;
        let needed = self.admit_checked_proposal(project, action, &checked)?;
        self.action_accounts(action, tasks::Funder::Task(holder))?;
        let Some(depth) = distance(self, limits, proposer, holder) else { return Err(tasks::Refusal::Reference) };
        if covers_task(self, &needed, holder, depth, project) { Ok(()) } else { Err(tasks::Refusal::Funding) }
    }
    /// Revisit pending task and person holders after a project policy or role change.
    #[must_use]
    pub fn proposal_recheck_project(&self, limits: &Limits, project: u32, decision: Wall) -> Queue<tasks::Event> {
        let mut out = Queue::uncapped();
        for view in self.tasks.view_tasks() {
            if view.project == project
                && let Some(event) = self.proposal_recheck(limits, view.number, decision, false)
            {
                out.push(event);
            }
        }
        out
    }

    pub(crate) fn proposal_recheck(
        &self,
        limits: &Limits,
        proposer: u64,
        decision: Wall,
        include_policy: bool,
    ) -> Option<tasks::Event> {
        let record = self.tasks.task(proposer)?;
        let proposal = record.proposal.as_ref()?;
        let current = match proposal.state {
            tasks::ProposalState::Pending { holder, .. } => holder,
            tasks::ProposalState::Accepted { .. }
            | tasks::ProposalState::Rejected { .. }
            | tasks::ProposalState::Withdrawn => return None,
        };
        if !include_policy && let tasks::ProposalHolder::Policy { .. } = current {
            return None;
        }
        let next = self.proposal_holder(limits, proposer, &proposal.action, proposal.as_holder, None, decision)?;
        if current == next {
            return None;
        }
        Some(tasks::Event::StalledProposal {
            proposer,
            proposal: proposal.number,
            from: current,
            revision: record.revision,
            holder: next,
        })
    }

    /// Whether a person's current role may decide this proposal kind.
    #[must_use]
    pub fn proposal_policy_standing(&self, person: u64, project: u32, kind: authority::ProposalKind) -> bool {
        let Some(role) = self.people.role(person, project) else { return false };
        let Some(policy) = self.authority.role(project, role.number()) else { return false };
        policy.decides.allows(kind)
    }

    /// The task and authority kinds of a proposal action.
    #[must_use]
    pub fn proposal_kind(action: &tasks::ProposalAction) -> (tasks::ProposalKind, Option<authority::ProposalKind>) {
        kind(action)
    }

    #[expect(clippy::result_large_err, reason = "keep the name and reason of the refused recipe")]
    pub(crate) fn check_proposal_recipes(
        &self,
        limits: &Limits,
        creator: tasks::Party,
        action: &tasks::ProposalAction,
    ) -> Result<(), tasks::Problem> {
        if let tasks::ProposalAction::Batch(batch) = action {
            let parent = crate::settings::binding::creator_task(creator);
            let _bindings = self.bind_batch(limits, parent, batch, None)?;
            let origin = if parent.is_some() { tasks::RecipeOrigin::Delegate } else { tasks::RecipeOrigin::Party };
            self.tasks.check_recipes(&limits.tasks, creator, origin, batch, None)?;
        }
        Ok(())
    }

    /// Translate a proposal action for authority admission.
    pub fn proposal_action_for_check(
        &self,
        limits: &Limits,
        creator: tasks::Party,
        action: &tasks::ProposalAction,
        decision: Wall,
        given: Option<people::Given>,
    ) -> Result<authority::Action, tasks::Refusal> {
        let bindings = if let tasks::ProposalAction::Batch(batch) = action {
            match self.bind_batch(limits, crate::settings::binding::creator_task(creator), batch, None) {
                Ok(bindings) => bindings,
                Err(problem) => return Err(problem.why),
            }
        } else {
            Box::new([])
        };
        action_for_check(self, action, decision, &bindings, given).ok_or(tasks::Refusal::AuthorityShape)
    }

    /// Whether one ancestor can decide this proposal.
    #[must_use]
    pub fn proposal_covers_task(
        &self,
        needed: &authority::Authority,
        ancestor: u64,
        distance: u32,
        project: u32,
    ) -> bool {
        covers_task(self, needed, ancestor, distance, project)
    }

    /// Distance from a proposer to a named ancestor, if live.
    #[must_use]
    pub fn proposal_distance(&self, limits: &Limits, proposer: u64, holder: u64) -> Option<u32> {
        distance(self, limits, proposer, holder)
    }

    /// Whether one party can decide this proposal.
    #[must_use]
    pub fn proposal_covers_person(
        &self,
        limits: &Limits,
        needed: &authority::Authority,
        person: u64,
        project: u32,
        kind: authority::ProposalKind,
    ) -> bool {
        covers_person(self, (limits.tasks.depth, limits.tasks.tree_tasks), needed, person, project, kind)
    }

    /// Choose the next live proposal holder after any passed holder.
    #[must_use]
    pub fn proposal_holder(
        &self,
        limits: &Limits,
        proposer: u64,
        action: &tasks::ProposalAction,
        as_holder: bool,
        after: Option<tasks::ProposalHolder>,
        decision: Wall,
    ) -> Option<tasks::ProposalHolder> {
        holder(self, (limits.tasks.depth, limits.tasks.tree_tasks), proposer, action, as_holder, after, decision)
    }

    /// Whether a pending proposal has a further covering holder at the core's clock
    /// (domain/tasks/README.md, 8), for its inspection adapter.
    #[must_use]
    pub fn inspection_proposal_has_further(&self, proposer: u64, proposal: u64) -> bool {
        let Some(row) = self.tasks.proposal(proposer, proposal) else { return false };
        let tasks::ProposalState::Pending { holder: current, .. } = row.state else { return false };
        holder(
            self,
            self.config.proposal_bounds(),
            proposer,
            &row.action,
            row.as_holder,
            Some(current),
            self.decision.wall(),
        )
        .is_some()
    }
}

/// Extract one immutable person-facing final decision from the child's durable row.
#[expect(clippy::too_many_lines, reason = "classify each durable decision and nondecision record")]
pub(crate) fn decision_record(row: &tasks::Stored, at: Wall) -> Option<ProposalDecisionRecord> {
    match row {
        tasks::Stored::PersonProposal(row) | tasks::Stored::DecidedProposal(row) => {
            let (by, choice) = match &row.state {
                tasks::PersonProposalState::Accepted { by: tasks::Party::Person(by) }
                | tasks::PersonProposalState::SettingsAccepted { by: tasks::Party::Person(by), .. } => {
                    (*by, people::ProposalChoice::Accepted)
                }
                tasks::PersonProposalState::Rejected { by: tasks::Party::Person(by), .. } => {
                    (*by, people::ProposalChoice::Rejected)
                }
                tasks::PersonProposalState::Withdrawn { .. } => (row.proposer, people::ProposalChoice::Withdrawn),
                tasks::PersonProposalState::Pending { .. }
                | tasks::PersonProposalState::SettingsAccepted {
                    by: tasks::Party::Task(_) | tasks::Party::Deployment { .. },
                    ..
                }
                | tasks::PersonProposalState::Accepted {
                    by: tasks::Party::Task(_) | tasks::Party::Deployment { .. },
                }
                | tasks::PersonProposalState::Rejected {
                    by: tasks::Party::Task(_) | tasks::Party::Deployment { .. },
                    ..
                } => return None,
            };
            Some(ProposalDecisionRecord {
                project: row.project,
                proposer: people::Proposer::Party(row.proposer),
                proposal: row.number,
                kind: match row.action {
                    tasks::PersonAction::Settings { .. } => tasks::ProposalKind::Settings,
                    tasks::PersonAction::Batch(_) => tasks::ProposalKind::Batch,
                    tasks::PersonAction::Amend { .. } => tasks::ProposalKind::Amend,
                },
                by,
                at: match row.state {
                    tasks::PersonProposalState::Withdrawn { at } => at,
                    tasks::PersonProposalState::Pending { .. }
                    | tasks::PersonProposalState::SettingsAccepted { .. }
                    | tasks::PersonProposalState::Accepted { .. }
                    | tasks::PersonProposalState::Rejected { .. } => at,
                },
                choice,
                created: if choice == people::ProposalChoice::Accepted {
                    match (row.batch().first(), row.batch().last()) {
                        (Some(first), Some(last)) => Some((first.number, last.number)),
                        (None, _) | (_, None) => None,
                    }
                } else {
                    None
                },
            })
        }
        tasks::Stored::History(history) => {
            let proposal = history.proposal.as_ref()?;
            let (by, choice) = match &proposal.state {
                tasks::ProposalState::Accepted { by: tasks::Party::Person(by) } => {
                    (*by, people::ProposalChoice::Accepted)
                }
                tasks::ProposalState::Rejected { by: tasks::Party::Person(by), .. } => {
                    (*by, people::ProposalChoice::Rejected)
                }
                tasks::ProposalState::Pending { .. }
                | tasks::ProposalState::Withdrawn
                | tasks::ProposalState::Accepted { by: tasks::Party::Task(_) | tasks::Party::Deployment { .. } }
                | tasks::ProposalState::Rejected {
                    by: tasks::Party::Task(_) | tasks::Party::Deployment { .. }, ..
                } => return None,
            };
            Some(ProposalDecisionRecord {
                project: proposal.project,
                proposer: people::Proposer::Task(proposal.proposer),
                proposal: proposal.number,
                kind: kind(&proposal.action).0,
                by,
                at,
                choice,
                created: None,
            })
        }
        tasks::Stored::Summary(_)
        | tasks::Stored::Retention(_)
        | tasks::Stored::Live(_)
        | tasks::Stored::Ended(_)
        | tasks::Stored::Ledger(_)
        | tasks::Stored::Writer(_)
        | tasks::Stored::Result(_)
        | tasks::Stored::EndedByParty(_)
        | tasks::Stored::EndedByProject(_)
        | tasks::Stored::EndedWorkByProject(_)
        | tasks::Stored::EndedDelegate(_)
        | tasks::Stored::Delegate(_)
        | tasks::Stored::Update(_)
        | tasks::Stored::Pool(_)
        | tasks::Stored::ClosedLedger(_)
        | tasks::Stored::PlacedHold(_)
        | tasks::Stored::Work(_)
        | tasks::Stored::LiveCold { .. }
        | tasks::Stored::Stub(_)
        | tasks::Stored::Activity(_)
        | tasks::Stored::Attempt(_)
        | tasks::Stored::Timeline(_)
        | tasks::Stored::TimelineIndex(_)
        | tasks::Stored::TimelineSeal(_)
        | tasks::Stored::Hold(_) => None,
    }
}

impl Core {
    pub(crate) fn release_proposal_admit(
        &self,
        proposer: u64,
        task: u64,
        hold: u64,
        revision: u64,
        depth: u32,
    ) -> Result<(), tasks::Refusal> {
        let row = self.tasks.task(task).ok_or(tasks::Refusal::Unknown)?;
        let mut at = task;
        let mut above = false;
        for _ in 0..=depth {
            if at == proposer {
                above = true;
                break;
            }
            match self.tasks.task(at).ok_or(tasks::Refusal::Unknown)?.requester {
                tasks::Party::Task(parent) => at = parent,
                tasks::Party::Person(_) | tasks::Party::Deployment { .. } => break,
            }
        }
        if !above {
            return Err(tasks::Refusal::Reference);
        }
        if row.placed != Some(hold) {
            return Err(match self.tasks.placed_on(task) {
                Some(now) => tasks::Refusal::Placed { hold: now.number },
                None => tasks::Refusal::State,
            });
        }
        let hold = self.tasks.placed_hold(hold).ok_or(tasks::Refusal::Unknown)?;
        if hold.revision != revision || hold.lifted {
            return Err(tasks::Refusal::HoldRevision { revision: hold.revision });
        }
        Ok(())
    }
}

pub(crate) const fn placed_release(action: &tasks::ProposalAction) -> bool {
    match action {
        tasks::ProposalAction::ReleasePlaced { .. } => true,
        tasks::ProposalAction::Settings { .. }
        | tasks::ProposalAction::Batch(_)
        | tasks::ProposalAction::Effect { .. }
        | tasks::ProposalAction::ProcedureEffect { .. }
        | tasks::ProposalAction::Amend { .. }
        | tasks::ProposalAction::Widen { .. }
        | tasks::ProposalAction::Release { .. } => false,
    }
}
