//! A batch names only people held by the core before any task child changes
//! (jig/docs/design/domain/engine/decisions.md, 1.1).
#![expect(clippy::result_large_err, reason = "batch admission keeps the task child's exact refusal without allocation")]
use crate::Core;
use jig_domain_contract::procedures;
use jig_domain_tasks as tasks;
use skein_lib::ReplyTo;

impl Core {
    /// Read-only admission for an application Make, after its resource reports
    /// and without a party's held dependency loads (domain/authority.md, 6.3).
    pub fn check_make(&self, limits: &crate::Limits, make: &procedures::Up) -> Result<(), tasks::Refusal> {
        let (creator, origin, batch, places) = match make {
            procedures::Up::Make { creator, maker, batch, places, .. } => {
                (*creator, tasks::MakeOrigin::Ordinary(*maker), batch, places.as_ref())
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
            | procedures::Up::Repair(_) => return Err(tasks::Refusal::Batch),
        };
        let mut batch = batch.clone();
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

    /// Give a seeded making an internal reply right when it names no reply of its own.
    pub(crate) fn bind_seeded_goal(&mut self, reply: Option<ReplyTo>) -> ReplyTo {
        match reply {
            Some(reply) => reply,
            None => {
                let token = self.internal(crate::routing::flight::Internal::Admission);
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
        if tracked > limits.tasks.tasks.saturating_sub(self.projections.len()) {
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
        self.resolve_llm(limits, batch, bindings)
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
