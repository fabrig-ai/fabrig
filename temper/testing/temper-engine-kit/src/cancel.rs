//! A person's hand on a task's run: cancelling it, and letting a run left unanswered go on.
use crate::D;
use crate::agents::charters;
use jig_domain_contract::ops::Op;
use jig_domain_tasks as tasks;
use temper_engine_domain::{self as engine, Key, Record};

impl D {
    /// The person cancels the task, as the page's Cancel does. Its runs, and those of the tasks below it, that
    /// are running stop as the worker stops them: each answers parked. Nothing else moves until the deployment
    /// goes on.
    pub fn cancel(&mut self, task: u64) {
        let mut below = vec![task];
        let mut next = 0;
        while let Some(&one) = below.get(next) {
            below.extend(self.children(one));
            next += 1;
        }
        let runs: Vec<_> = below.into_iter().filter_map(|one| self.running(one)).collect();
        self.act_on(task, Op::Cancel { task, reason: b"stop this work".as_slice().into(), grace: None });
        for run in runs {
            let event = self.world.protocol.answer(
                crate::CHANNEL,
                run.task,
                run.attempt,
                5,
                tasks::End::Parked,
                engine::Parts::none(),
            );
            self.world.send(event);
        }
    }

    /// The person cancels the task for `reason`, as the page's Cancel does, and the deployment hears of it. No run
    /// is stopped here: a task of the forge's own, a landing or a close step, has none.
    pub fn cancel_task(&mut self, task: u64, reason: &str) {
        self.act_on(task, Op::Cancel { task, reason: reason.as_bytes().into(), grace: None });
        self.run_until_quiet();
    }

    /// The worker stops the task's run the deployment told it to cancel: the run answers parked, and the task goes
    /// on to its ending.
    pub fn worker_stops(&mut self, task: u64) {
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} has no run to stop"));
        let event = self.world.protocol.answer(
            crate::CHANNEL,
            run.task,
            run.attempt,
            5,
            tasks::End::Parked,
            engine::Parts::none(),
        );
        self.world.send(event);
        self.run_until_quiet();
    }

    /// The runs a task's delegates left unanswered (`Act::Wait`) answer as their roles do by default: a producer
    /// delivers its change.
    pub fn resume(&mut self, task: u64) {
        let runs = self.world.assigned[..self.agents.runs].to_vec();
        for run in runs {
            if run.requester != tasks::Party::Task(task) || self.running(run.task).is_none() {
                continue;
            }
            let role = charters().get(&run.charter).cloned();
            assert_eq!(role.as_deref(), Some(b"implementer".as_slice()), "only a producer's run is resumed");
            self.implementer(&run);
        }
    }

    /// The task's current run, when it is running.
    fn running(&self, task: u64) -> Option<engine::Assignment> {
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
            self.world.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task))))
        else {
            return None;
        };
        if !matches!(row.phase, tasks::Phase::Active(tasks::Active::Running { .. })) {
            return None;
        }
        self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task && run.attempt == row.attempt)
            .cloned()
    }
}
