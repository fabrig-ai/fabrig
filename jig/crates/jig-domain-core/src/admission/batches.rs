//! A batch names only people held by the core before any task child changes
//! (jig/docs/design/domain/engine/decisions.md, 1.1).
#![expect(clippy::result_large_err, reason = "batch admission keeps the task child's exact refusal without allocation")]
use crate::Core;
use alloc::boxed::Box;
use jig_domain_contract::procedures;
use jig_domain_tasks as tasks;
use skein_lib::ReplyTo;

pub(crate) struct PreparedPartyPerson {
    person: u64,
    member: tasks::New,
    opens: (Option<procedures::OpenPeriod>, Option<procedures::CarvePool>),
}

impl PreparedPartyPerson {
    pub(crate) fn number(&self) -> u64 {
        self.member.number
    }

    pub(crate) fn bind(self, reply: ReplyTo) -> procedures::PartyPerson {
        procedures::PartyPerson { reply, person: self.person, member: self.member, opens: self.opens }
    }
}

impl Core {
    /// Read-only admission for a translated batch, after its resource reports
    /// and without a party's held dependency loads (domain/authority.md, 6.3).
    pub fn check_make(&self, limits: &crate::Limits, make: &procedures::Up) -> Result<(), tasks::Refusal> {
        let (creator, origin, batch, places) = match make {
            procedures::Up::Make { creator, maker, batch, places, .. } => {
                (*creator, tasks::MakeOrigin::Ordinary(*maker), batch, places.as_ref())
            }
            procedures::Up::MakeSameDecision { creator, batch, .. } => {
                (*creator, tasks::MakeOrigin::Ordinary(None), batch, [].as_slice())
            }
            procedures::Up::MakeApplicationDelegate { task, batch, .. } => {
                (tasks::Party::Task(*task), tasks::MakeOrigin::ApplicationDelegate, batch, [].as_slice())
            }
            procedures::Up::Seed { .. }
            | procedures::Up::SeedPerson { .. }
            | procedures::Up::Step { .. }
            | procedures::Up::Waits { .. }
            | procedures::Up::Wake { .. }
            | procedures::Up::Control { .. }
            | procedures::Up::MakePersonQuestion(_)
            | procedures::Up::MakePersonApproval(_)
            | procedures::Up::MakePartyPerson(_)
            | procedures::Up::Repair(_) => return Err(tasks::Refusal::Batch),
        };
        self.check_make_batch(limits, creator, origin, batch, places)
    }

    pub(crate) fn check_make_batch(
        &self,
        limits: &crate::Limits,
        creator: tasks::Party,
        origin: tasks::MakeOrigin,
        batch: &[tasks::New],
        places: &[tasks::DependencyPlace],
    ) -> Result<(), tasks::Refusal> {
        let mut batch: Box<[tasks::New]> = batch.into();
        if let Err(problem) = self.make_room(limits, creator, &batch) {
            return Err(problem.why);
        }
        let bindings = match self.bind_batch(limits, crate::settings::binding::creator_task(creator), &batch, None) {
            Ok(bindings) => bindings,
            Err(problem) => return Err(problem.why),
        };
        if let Err(problem) = self.admit_batch(limits, creator, &batch, &bindings) {
            return Err(problem.why);
        }
        crate::effects::resources::check_make(self, &limits.tasks, creator, &mut batch)?;
        if origin == tasks::MakeOrigin::ApplicationDelegate
            && let tasks::Party::Task(task) = creator
        {
            self.check_application_person(task, &batch)?;
        }
        let reads_project = origin.party().is_none() && self.creator_reads_project(creator);
        match self.tasks.check_make_with_charters(
            &limits.tasks,
            creator,
            origin,
            &batch,
            places,
            reads_project,
            &bindings,
        ) {
            Ok(()) => Ok(()),
            Err(problem) => Err(problem.why),
        }
    }

    /// Prepare a party's no-spend report question as a Create, without opening its funder yet
    /// (jig/docs/design/domain/authority.md, 6.3).
    pub(crate) fn prepare_party_person(
        &mut self,
        env: &skein_lib::Env<crate::Limits>,
        project: u32,
        person: u64,
        address: tasks::PersonAddress,
        words: Box<[u8]>,
        report_bytes: u32,
    ) -> Result<PreparedPartyPerson, jig_domain_people::Refusal> {
        use jig_domain_people as people;
        use skein_lib::Token;
        self.start_input();
        if !self.open_project(project) {
            return Err(people::Refusal::Unknown);
        }
        let role = self.people.role(person, project).ok_or(people::Refusal::Role { held: None })?;
        let member = people::Member {
            cadence: None,
            charter: None,
            recipe: None,
            recipes: None,
            symbols: Box::new([]),
            llm: None,
            deadline: people::Deadline::Named,
            executor: people::TaskExecutor::Person(match address {
                tasks::PersonAddress::Person(person) => people::PersonAddress::Person(person),
                tasks::PersonAddress::Role(role) => people::PersonAddress::Role(role),
            }),
            words,
            parameters: Box::new([]),
            inputs: Box::new([]),
            budget: people::Budget::Named,
            named: Box::new([]),
            contract: people::Contract::Report { words: report_bytes },
            authority: people::Authority {
                tools: 0,
                models: None,
                grants: Box::new([]),
                delegation: people::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 },
                spend: 0,
                deadline: None,
                notes: 0,
                note_resources: Box::new([]),
            },
            wake: None,
            dependencies: Box::new([]),
            tracked: None,
            label: 0,
            flags: people::Flags { listed: true, ..people::Flags::PLAIN },
        };
        let mut creation = crate::routing::party::create::Creation {
            request: Token::new(0),
            person,
            project,
            role,
            beneath: None,
            batch: Box::new([member]),
        };
        let checked = crate::routing::party::create::checked(self, env, &mut creation, false)?;
        let member = checked.members.into_iter().next().expect("one checked person task");
        let number = member.number;
        let pool = tasks::CompoundContext {
            by: tasks::Party::Person(person),
            project,
            period: self.period(project),
            pool_budget: self.pool_budget(project, person),
            period_budget: match self.authority.policy(project) {
                Some(policy) => policy.period_spend,
                None => 0,
            },
        };
        if let Err(why) = self.tasks.check_make_opening_pool(&env.limits.tasks, pool, person, &member) {
            return Err(crate::routing::refusals::permanent_task_refusal(self, Some(number), why));
        }
        let opens = self.person_pool_opens(project, person);
        Ok(PreparedPartyPerson { person, member, opens })
    }

    /// An application's questions use the task's delegation, except for a procedure's own approval ask.
    pub(crate) fn check_application_person(&self, task: u64, batch: &[tasks::New]) -> Result<(), tasks::Refusal> {
        for member in batch {
            if let tasks::Executor::Person(_) = member.executor {
                let mut context = self.tasks.delegation(task).ok_or(tasks::Refusal::Unknown)?;
                let executor =
                    self.delegation_executor(context.project, member.executor).ok_or(tasks::Refusal::Executor)?;
                if let Some(parent) = self.tasks.task(task)
                    && procedure_approval(parent, member)
                {
                    if context.tasks_left == 0 {
                        return Err(tasks::Refusal::Tree);
                    }
                    if context.authority.delegation.depth == 0 {
                        return Err(tasks::Refusal::Depth);
                    }
                    // Replace only the executor check against this task. The checker still applies
                    // both current ceilings and keeps the original accounting and depth.
                    context.authority.delegation.kinds = Box::new([executor.contract()]);
                }
                let member = jig_domain_authority::Delegate {
                    executor,
                    authority: crate::translate::tasks_authority(&member.authority),
                    symbolic: Box::new([]),
                };
                let mut findings = skein_lib::Queue::uncapped();
                let checked = self.connector_batch_admit(
                    context.project,
                    &context.authority,
                    context.numbers,
                    context.tasks_left,
                    Box::new([member]),
                    &mut findings,
                );
                if checked.answer != jig_domain_authority::Answer::Allow {
                    return Err(tasks::Refusal::Executor);
                }
            }
        }
        Ok(())
    }

    /// Give a translated making an internal reply right when it names no reply of its own.
    pub(crate) fn bind_make_reply(&mut self, reply: Option<ReplyTo>) -> ReplyTo {
        match reply {
            Some(reply) => reply,
            None => {
                let token = self.flights.internal(crate::routing::flight::Internal::Admission);
                ReplyTo::new(token)
            }
        }
    }

    pub(crate) fn make_room(
        &self,
        limits: &crate::Limits,
        creator: tasks::Party,
        batch: &[tasks::New],
    ) -> Result<(), tasks::Problem> {
        let mut tracked = 0_u32;
        for row in batch {
            if row.tracked.is_some() {
                tracked = tracked.saturating_add(1);
            }
        }
        if tracked > limits.tasks.tasks.saturating_sub(self.effects.projections().len()) {
            let capacity =
                tasks::Capacity::batch(creator, batch, None, tasks::CapacityCause::Tasks { limit: limits.tasks.tasks });
            return Err(tasks::Problem::capacity(None, tasks::Refusal::Live, capacity));
        }
        Ok(())
    }

    pub(crate) fn admit_batch(
        &self,
        limits: &crate::Limits,
        creator: tasks::Party,
        batch: &[tasks::New],
        bindings: &[Option<tasks::CharterBinding>],
    ) -> Result<(), tasks::Problem> {
        if let tasks::Party::Person(person) = creator
            && self.people.identity(person).is_none()
        {
            let task = match batch.first() {
                Some(row) => Some(row.number),
                None => None,
            };
            return Err(tasks::Problem::new(task, tasks::Refusal::Unknown));
        }
        self.batch_people(batch)?;
        self.check_job_workers(batch)?;
        self.resolve_llm(limits, batch, bindings)
    }

    /// Check the named workers when a prepared batch is admitted (jig/docs/design/domain/engine/fleet.md, 2).
    pub(crate) fn check_job_workers(&self, batch: &[tasks::New]) -> Result<(), tasks::Problem> {
        for member in batch {
            if let tasks::Executor::Job { .. } = member.executor
                && let Some(spec) = &member.spec.job
                && let Err(why) = crate::runs::delegation::check_job_worker(self.settings.current(), spec.worker)
            {
                return Err(tasks::Problem::new(Some(member.number), why));
            }
        }
        Ok(())
    }

    pub(crate) fn batch_people(&self, batch: &[tasks::New]) -> Result<(), tasks::Problem> {
        for row in batch {
            if let tasks::Executor::Person(tasks::PersonAddress::Person(person)) = row.executor
                && self.people.identity(person).is_none()
            {
                return Err(tasks::Problem::new(Some(row.number), tasks::Refusal::Unknown));
            }
            if let tasks::Funder::Pool { person, .. } = row.funder
                && self.people.identity(person).is_none()
            {
                return Err(tasks::Problem::new(Some(row.number), tasks::Refusal::Unknown));
            }
            if let Some(template) = &row.recurring {
                self.batch_people(&template.batch)?;
            }
        }
        Ok(())
    }
}

fn procedure_approval(parent: &tasks::TaskRecord, member: &tasks::New) -> bool {
    let tasks::Executor::Procedure { connector, .. } = parent.executor() else { return false };
    let tasks::Contract::Approval { part, .. } = &member.contract else { return false };
    let authority = &member.authority;
    part.connector == connector
        && part.kind == tasks::PartKind::Procedure
        && part.key == tasks::PartKey::Number(parent.number)
        && member.numbers.budget == 0
        && authority.budget.spend == 0
        && authority.tools == tasks::Tools(0)
        && authority.models == tasks::Models::Named(0)
        && authority.grants.is_empty()
        && authority.notes == tasks::Scopes(0)
        && authority.note_resources.is_empty()
        && authority.delegation.kinds.is_empty()
        && authority.delegation.tasks == 0
        && authority.delegation.depth == 0
}
