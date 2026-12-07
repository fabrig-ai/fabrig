//! Connector vocabulary crossing the application's root in jig's terms.
//! Closed at once (jig/docs/design/domain/people/acts.md, 2).
//! The root translates numbered connectors' own types to these values;
//! connector-owned payloads remain with their owner (domain/connectors.md, 2).

pub use jig_domain_core_vocabulary::effects::connector::*;

use alloc::boxed::Box;
use jig_domain_authority as authority;
use jig_domain_contract::{
    Up,
    procedures::{self, CarvePool, OpenPeriod, RepairSeed},
    resources, topics,
};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{List, Queue, ReplyTo, Wall};

use crate::{Core, Family, fresh, translate};

const _: () =
    assert!(authority::NO_PROJECT == people::DEPLOYMENT, "projectless authority and people use the same number");

impl Core {
    /// Whether a project or deployment effect requirement names this
    /// connector's landing gate on the resource.
    #[must_use]
    pub fn connector_gate_required(
        &self,
        project: u32,
        connector: u16,
        name: &authority::Name,
        parameters: u32,
        project_scope: bool,
    ) -> bool {
        let requirements = if project_scope {
            match self.authority.policy(project) {
                Some(policy) => &policy.requirements,
                None => return false,
            }
        } else {
            &self.authority.rules().requirements
        };
        for requirement in requirements.as_ref() {
            if requirement.connector == connector
                && requirement.kind == 4
                && requirement.judge.connector == connector
                && requirement.judge.requirement == 3
                && requirement.judge.parameters == parameters
                && authority::pattern_covers(&requirement.pattern, name)
            {
                return true;
            }
        }
        false
    }

    /// Bound a project-funded connector repair by current policy, period
    /// funding and the deployment's maximum run spend.
    #[must_use]
    pub fn connector_repair_authority(&self, project: u32) -> Option<authority::Authority> {
        if !self.open_project(project) {
            return None;
        }
        let policy = self.authority.policy(project)?;
        let mut given = policy.ceiling.clone();
        let period = self.period(project);
        let available = match self.tasks.funding(tasks::Funder::Period { project, period }) {
            Some(funding) => funding
                .numbers
                .budget
                .saturating_sub(funding.numbers.spent)
                .saturating_sub(funding.numbers.spent_below)
                .saturating_sub(funding.numbers.reserved),
            None => self.period_budget(project),
        };
        given.budget.spend = given.budget.spend.min(available).min(self.authority.rules().maximum_run_spend);
        if given.budget.spend == 0 && self.budgets_on() { None } else { Some(given) }
    }

    /// Allocate a person's task in no project (jig/docs/design/domain/authority.md, 6.1).
    /// None: the person is unknown, no task number is left, or the pool has no room for a run.
    pub(crate) fn person_seed(&mut self, person: u64) -> Option<PersonSeed> {
        self.start_input();
        self.people.identity(person)?;
        let (funder, numbers) = self.person_pool(people::DEPLOYMENT, person);
        let mut authority = self.authority.rules().ceiling.clone();
        authority.budget.spend = self.authority.rules().maximum_run_spend.min(
            numbers
                .budget
                .saturating_sub(numbers.spent)
                .saturating_sub(numbers.spent_below)
                .saturating_sub(numbers.reserved),
        );
        if self.budgets_on() && authority.budget.spend == 0 {
            return None;
        }
        authority.tools = authority::Tools(0);
        authority.grants = Box::new([]);
        authority.notes = authority::Scopes(0);
        authority.note_resources = Box::new([]);
        authority.delegation = authority::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        let number = fresh(&mut self.counters, Family::Task)?;
        let opens = self.person_pool_opens(people::DEPLOYMENT, person);
        Some(PersonSeed { number, funder, authority: translate::task_authority(&authority), opens })
    }

    /// Allocate a person's automatic work in a project (jig/docs/design/domain/authority.md, 6.2).
    /// None: no open project with a policy, no role, no pool room or no task number.
    pub(crate) fn pool_seed(&mut self, project: u32, person: u64) -> Option<RepairSeed> {
        self.start_input();
        if !self.open_project(project) {
            return None;
        }
        let mut authority = self.authority.policy(project)?.ceiling.clone();
        self.people.role(person, project)?;
        let (funder, numbers) = self.person_pool(project, person);
        let available = numbers
            .budget
            .saturating_sub(numbers.spent)
            .saturating_sub(numbers.spent_below)
            .saturating_sub(numbers.reserved);
        authority.budget.spend = authority.budget.spend.min(available).min(self.authority.rules().maximum_run_spend);
        if self.budgets_on() && authority.budget.spend == 0 {
            return None;
        }
        let number = fresh(&mut self.counters, Family::Task)?;
        let opens = self.person_pool_opens(project, person);
        Some(RepairSeed {
            number,
            project,
            funder,
            opens,
            budget: authority.budget.spend,
            authority: translate::task_authority(&authority),
        })
    }

    /// Allocate a policy-bounded connector repair before its root translates holdings.
    pub(crate) fn repair_seed(&mut self, project: u32) -> Option<RepairSeed> {
        self.start_input();
        let authority = self.connector_repair_authority(project)?;
        let number = fresh(&mut self.counters, Family::Task)?;
        let funder = tasks::Funder::Period { project, period: self.period(project) };
        let opens = self.repair_period_open(project, funder);
        Some(RepairSeed {
            number,
            project,
            funder,
            opens,
            budget: authority.budget.spend,
            authority: translate::task_authority(&authority),
        })
    }

    /// Prefer a funded repair, falling back to a procedure that needs no spend.
    pub(crate) fn repair_or_procedure_seed(&mut self, project: u32) -> Option<RepairSeed> {
        match self.repair_seed(project) {
            Some(seed) => Some(seed),
            None => self.procedure_seed(project),
        }
    }

    /// Allocate an application-made delegate without opening project funding.
    pub(crate) fn application_delegate_seed(&mut self, task: u64) -> Option<RepairSeed> {
        self.start_input();
        let context = self.tasks.delegation(task)?;
        let number = fresh(&mut self.counters, Family::Task)?;
        Some(RepairSeed {
            number,
            project: context.project,
            funder: tasks::Funder::Task(task),
            opens: (None, None),
            budget: 0,
            authority: context.authority,
        })
    }

    /// Allocate a deployment-started procedure task that runs no agent
    /// (jig/docs/design/domain/authority.md, 6): the project's ceiling authority
    /// and a budget of zero, so a period reserved whole never stops it. None
    /// only when the project is not open, has no policy or no task number is left.
    pub(crate) fn procedure_seed(&mut self, project: u32) -> Option<RepairSeed> {
        self.start_input();
        if !self.open_project(project) {
            return None;
        }
        let mut authority = self.authority.policy(project)?.ceiling.clone();
        authority.budget.spend = 0;
        let number = fresh(&mut self.counters, Family::Task)?;
        let funder = tasks::Funder::Period { project, period: self.period(project) };
        let opens = self.repair_period_open(project, funder);
        Some(RepairSeed { number, project, funder, opens, budget: 0, authority: translate::task_authority(&authority) })
    }

    fn repair_period_open(&mut self, project: u32, funder: tasks::Funder) -> (Option<OpenPeriod>, Option<CarvePool>) {
        let open = if self.tasks.funding(funder).is_none() {
            Some(OpenPeriod {
                reply_to: ReplyTo::new(self.flights.internal(crate::routing::flight::Internal::Admission)),
                project,
                period: self.period(project),
                budget: self.period_budget(project),
            })
        } else {
            None
        };
        (open, None)
    }

    /// Deployment procedures with no task budget spend only at the effect,
    /// from the current period (jig/docs/design/domain/authority.md, 6, and jig/docs/design/domain/authority-budgets.md, 1).
    /// These durable facts distinguish them from procedures funded by a task
    /// or a person's pool.
    pub(crate) fn procedure_effect_funder(&self, task: u64) -> Option<tasks::Funder> {
        let row = self.tasks.task(task)?;
        let procedure = match row.executor() {
            tasks::Executor::Procedure { .. } => true,
            tasks::Executor::Agent { .. } | tasks::Executor::Person(_) | tasks::Executor::Job { .. } => false,
        };
        let funded = match row.funder {
            tasks::Funder::Period { project, .. } => project == row.project,
            tasks::Funder::Task(_) | tasks::Funder::Pool { .. } | tasks::Funder::Recurring { .. } => false,
        };
        if row.requester != (tasks::Party::Deployment { project: row.project })
            || !procedure
            || row.numbers.budget != 0
            || row.authority.budget.spend != 0
            || !funded
        {
            return None;
        }
        Some(tasks::Funder::Period { project: row.project, period: self.period(row.project) })
    }

    /// Whether a live task may address a resource adopted into this project.
    #[must_use]
    pub fn connector_project(&self, task: u64, project: u32) -> bool {
        match self.tasks.delegation(task) {
            Some(context) => self.open_project(project) && context.project == project,
            None => false,
        }
    }

    /// Reserve identities and admit the connector's adopted parties as one
    /// atomic seed for the people child.
    #[expect(clippy::result_large_err, reason = "return the bounded contract outcome by value to the caller")]
    pub(crate) fn connector_adopt_parties(
        &mut self,
        limits: &people::Limits,
        project: u32,
        provider: u16,
        parties: Box<[AdoptedParty]>,
    ) -> Result<Box<[people::Seed]>, people::Outcome> {
        self.start_input();
        let Ok(capacity) = u32::try_from(parties.len()) else {
            return Err(people::Outcome::refused(people::Refusal::Limit { which: people::LimitKind::Roles }));
        };
        let mut seeds = List::with_capacity(capacity);
        let mut exhausted = false;
        for party in parties {
            match fresh(&mut self.counters, Family::Person) {
                Some(candidate) => {
                    seeds
                        .push(people::Seed {
                            identity: people::IdentityKey { provider, subject: party.subject },
                            candidate,
                            role: party.role,
                        })
                        .expect("bounded adopted parties");
                }
                None => exhausted = true,
            }
        }
        if exhausted || !self.people.can_seed(limits, project, seeds.as_slice()) {
            Err(people::Outcome::Again(people::Again::Busy))
        } else {
            Ok(seeds.into_boxed())
        }
    }

    /// Make a notice for connector-classified news, with a core-owned
    /// durable message number. Dropped news makes no notice.
    pub fn connector_news(
        &mut self,
        task: u64,
        subscription: u64,
        class: tasks::NewsClass,
        each: bool,
        words: Box<[u8]>,
        at: Wall,
    ) -> Option<topics::Up> {
        self.start_input();
        match class {
            tasks::NewsClass::Dropped => None,
            tasks::NewsClass::Wakes | tasks::NewsClass::Kept => {
                let mut word = tasks::Word {
                    forced: false,
                    number: 0,
                    from: tasks::Party::Task(task),
                    kind: tasks::MessageKind::News { subscription, class },
                    words,
                    at,
                    hits: 1,
                    eligible: false,
                    each,
                    passed: None,
                };
                if self.tasks.repeated_news(&self.config.wait_limits().tasks, task, &word) {
                    return None;
                }
                word.number = fresh(&mut self.counters, Family::Message).expect("news number admitted");
                Some(topics::Up::Notice { task, word })
            }
        }
    }

    /// Decide whether a connector's settled write holds or wakes its task.
    pub(super) fn outbox_outcome(
        &self,
        task: u64,
        connector: u16,
        entry: u64,
        outcome: OutboxOutcome,
        procedure: bool,
        account: Option<Box<[u8]>>,
    ) -> Option<Up> {
        let row = self.tasks.task(task);
        let cancelling = match row {
            Some(row) => match &row.phase {
                tasks::Phase::Closing(closing) | tasks::Phase::Held { was: tasks::Was::Closing(closing), .. } => {
                    match &closing.ending {
                        tasks::Ending::Cancelled { .. } => true,
                        tasks::Ending::Done(_) | tasks::Ending::Failed { .. } => false,
                    }
                }
                tasks::Phase::Waiting
                | tasks::Phase::Active(_)
                | tasks::Phase::Held { .. }
                | tasks::Phase::Ended(_) => false,
            },
            None => false,
        };
        if let Some(row) = row
            && let tasks::Phase::Held { why, source: Some(source), .. } = &row.phase
        {
            let same_entry = match source.as_ref() {
                tasks::HoldSource::Account { connector: owner, entry: Some(number), .. } => {
                    *owner == connector && *number == entry
                }
                tasks::HoldSource::Effect { connector: owner, entry: number } => {
                    account.is_some() && *owner == connector && *number == entry
                }
                tasks::HoldSource::Account { entry: None, .. }
                | tasks::HoldSource::Preparation { .. }
                | tasks::HoldSource::Resource(_)
                | tasks::HoldSource::Circle(_)
                | tasks::HoldSource::Wait { .. } => false,
            };
            let same_why = match outcome {
                OutboxOutcome::Failed | OutboxOutcome::Withdrawn => *why == tasks::Hold::EffectFailed,
                OutboxOutcome::Held { entry } => *why == (tasks::Hold::Uncertain { entry }),
                OutboxOutcome::Made | OutboxOutcome::NotMade | OutboxOutcome::Uncertain => false,
            };
            if same_entry && same_why {
                return None;
            }
        }
        let (why, hold_entry) = match outcome {
            OutboxOutcome::Held { entry } => (tasks::Hold::Uncertain { entry }, entry),
            OutboxOutcome::Failed if !procedure => (tasks::Hold::EffectFailed, entry),
            OutboxOutcome::Withdrawn if !cancelling && !procedure => (tasks::Hold::EffectFailed, entry),
            OutboxOutcome::Made | OutboxOutcome::Failed | OutboxOutcome::Withdrawn | OutboxOutcome::NotMade
                if procedure =>
            {
                return Some(Up::Procedures(procedures::Up::Wake { task }));
            }
            OutboxOutcome::Made
            | OutboxOutcome::Failed
            | OutboxOutcome::Withdrawn
            | OutboxOutcome::NotMade
            | OutboxOutcome::Uncertain => return None,
        };
        let source = match account {
            Some(words) => tasks::HoldSource::Account { connector, entry: Some(hold_entry), words },
            None => tasks::HoldSource::Effect { connector, entry: hold_entry },
        };
        Some(Up::Resources(resources::Up::Hold { fence: None, task, why, source: Some(Box::new(source)) }))
    }

    /// Decide a whole child batch from an agent or connector procedure.
    pub fn connector_batch_admit(
        &self,
        project: u32,
        creator: &tasks::Authority,
        numbers: tasks::Numbers,
        tasks_left: u32,
        members: Box<[authority::Delegate]>,
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Checked {
        authority::check_batch(
            &self.authority,
            &authority::BatchAsk {
                project,
                creator: translate::tasks_authority(creator),
                numbers: translate::authority_numbers(numbers),
                tasks_left,
                tasks: members,
            },
            findings,
        )
    }

    /// Name the requirements whose connector facts must be supplied before
    /// this effect can be decided.
    #[must_use]
    pub fn connector_needed_judges(&self, project: u32, effect: &authority::Effect) -> Option<List<authority::Judge>> {
        authority::needed_judges(&self.authority, project, effect)
    }

    /// Check a connector-described projection against live project grants and
    /// requirements, independently of goal grants and funding (domain/authority.md, 6).
    pub fn connector_goal_effect_admit(
        &self,
        project: u32,
        description: &EffectDescription,
        now: Wall,
        given: &[authority::Given],
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        if description.connector != description.effect.connector {
            return authority::Answer::Refuse;
        }
        authority::check_projection(
            &self.authority,
            project,
            &super::resources::effect(self, project, description.effect.clone()),
            now,
            given,
            findings,
        )
    }

    /// Check the write named by a connector for a run being prepared.
    pub fn connector_run_write_admit(
        &self,
        context: &tasks::RunContext,
        effect: authority::Effect,
        now: Wall,
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        self.run_write_preflight(context.task, Some(effect), now, findings)
    }

    pub(crate) fn run_write_preflight(
        &self,
        task: u64,
        effect: Option<authority::Effect>,
        now: Wall,
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        let Some(current) = self.tasks.run_context(task) else { return authority::Answer::Wait };
        let Ok(choice) = self.run_choice(task) else { return authority::Answer::Wait };
        self.run_write_with_bindings(&current, effect, now, (&choice.accounts, false), findings)
    }

    /// An admitted call uses the bindings of its running attempt, not a new placement probe.
    pub(crate) fn connector_call_write_admit(
        &self,
        key: crate::CallKey,
        context: &tasks::RunContext,
        effect: authority::Effect,
        now: Wall,
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        let Some(proof) = self.runs.proof(key.task) else { return authority::Answer::Wait };
        if proof.attempt != key.attempt {
            return authority::Answer::Wait;
        }
        self.run_write_with_bindings(context, Some(effect), now, (&proof.accounts, true), findings)
    }

    fn run_write_with_bindings(
        &self,
        current: &tasks::RunContext,
        effect: Option<authority::Effect>,
        now: Wall,
        (bindings, claimed): (&[authority::AccountBinding], bool),
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        let numbers = translate::authority_numbers(current.numbers);
        let mut authority = translate::tasks_authority(&current.authority);
        authority.budget.deadline = self.tasks.deadline(current.task, now);
        let budget =
            authority::run_spend(self.authority.rules(), self.counters.deployment.budgets, &authority, numbers);
        let mut accounts = List::with_capacity(tasks::MODELS);
        for binding in bindings {
            accounts
                .push(authority::AccountCheck { binding: *binding, usable: true, host_eligible: true })
                .expect("checked providers");
        }
        let ask = authority::RunAsk {
            project: current.project,
            authority,
            numbers,
            budget,
            reserve: self.run_reserve(current.task),
            wall: now,
            main_provider: match bindings.first() {
                Some(binding) => binding.provider,
                None => 0,
            },
            accounts: accounts.into_boxed(),
            credentials: self.run_credentials_check(current.task, self.decision.now()),
            writes: match effect {
                Some(effect) => Box::new([authority::Write {
                    effect: super::resources::effect(self, current.project, effect),
                    held: authority::Writer::Task,
                }]),
                None => Box::new([]),
            },
        };
        let answer = if claimed {
            authority::check_live_run(&self.authority, &ask, findings)
        } else {
            authority::check_run(&self.authority, &ask, findings)
        };
        answer.verdict()
    }

    /// Decide authority for a connector-described effect. The root gives
    /// verdicts only after asking the named judges through their connectors.
    pub fn connector_effect_admit(
        &self,
        task: u64,
        description: &EffectDescription,
        now: Wall,
        verdicts: &[authority::Given],
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        if description.connector != description.effect.connector {
            return authority::Answer::Refuse;
        }
        let Some(context) = self.tasks.delegation(task) else { return authority::Answer::Refuse };
        let period = self.procedure_effect_funder(task);
        let mut given = translate::tasks_authority(&context.authority);
        let mut numbers = translate::authority_numbers(context.numbers);
        if period.is_some() {
            // Check every permission and both ceilings at the described price;
            // this task has no allotment to widen. Available funds are checked below.
            let maximum = description.effect.price.unwrap_or(0);
            given.budget.spend = maximum;
            numbers = authority::Numbers { budget: maximum, spent: 0, spent_below: 0, reserved: 0 };
        }
        let answer = authority::check_effect(
            &self.authority,
            &authority::EffectAsk {
                project: context.project,
                authority: given,
                numbers,
                effect: super::resources::effect(self, context.project, description.effect.clone()),
                now,
            },
            verdicts,
            findings,
        );
        if let Some(maximum) = description.effect.price
            && maximum != 0
            && answer == authority::Answer::Allow
        {
            let funder = period.unwrap_or(tasks::Funder::Task(task));
            if let Some(funder) = period {
                let Some(row) = self.tasks.funding(funder) else { return authority::Answer::Wait };
                let numbers = translate::authority_numbers(row.numbers);
                if self.budgets_on() && maximum > authority::left(numbers) {
                    return authority::Answer::Wait;
                }
                if authority::charge(numbers, maximum, jig_domain_contract::settings::Budgets::Off).is_none() {
                    findings.push(authority::Finding::Arithmetic);
                    return authority::Answer::Refuse;
                }
            }
            if !self.tasks.effect_charge_fits(funder, maximum) {
                findings.push(authority::Finding::Arithmetic);
                return authority::Answer::Refuse;
            }
        }
        answer
    }

    /// Decide authority for a connector read described in jig's terms.
    pub fn connector_read_admit(
        &self,
        task: u64,
        effect: authority::Effect,
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        let Some(context) = self.tasks.delegation(task) else { return authority::Answer::Refuse };
        authority::check_call(
            &self.authority,
            &authority::CallAsk {
                project: context.project,
                authority: translate::tasks_authority(&context.authority),
                family: self.settings.configured().tools.read,
                call: authority::Call::Read(effect),
            },
            findings,
        )
    }
}

impl Core {
    /// An offered topic needs subscribe and a read grant on every described resource.
    pub fn topic_admit(
        &self,
        key: crate::CallKey,
        resources: &[authority::Effect],
        findings: &mut Queue<authority::Finding>,
    ) -> authority::Answer {
        let Some(context) = self.tasks.delegation(key.task) else { return authority::Answer::Refuse };
        if resources.is_empty() {
            return authority::Answer::Refuse;
        }
        for resource in resources {
            let answer = authority::check_call(
                &self.authority,
                &authority::CallAsk {
                    project: context.project,
                    authority: translate::tasks_authority(&context.authority),
                    family: self.settings.configured().tools.subscribe,
                    call: authority::Call::Read(resource.clone()),
                },
                findings,
            );
            if answer != authority::Answer::Allow {
                return answer;
            }
        }
        authority::Answer::Allow
    }
}
