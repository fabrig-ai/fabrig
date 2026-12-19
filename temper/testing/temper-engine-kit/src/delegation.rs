//! A delegating run's calls as a story makes them while its run is live: a call from a run a script left
//! unanswered, and the delegations that reach past a run's own: in order.
use crate::D;
use crate::agents::live;
use temper_engine_domain::{self as engine, CallAnswer, Tool};

impl D {
    /// The run of `task` that a script left unanswered (`Act::Wait`) makes this call and the wait for it to
    /// settle: its answer, also kept in `called`.
    pub fn call_from(&mut self, task: u64, tool: Tool) -> CallAnswer {
        let attempt = live(&self.world, task).attempt;
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task && run.attempt == attempt)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} has no run to call from"));
        let number = self.call_number();
        let answer = self.world.scripted_call(&run, number, tool.clone());
        self.called.push(crate::Called { task, tool, answer: answer.clone() });
        self.run_until_quiet();
        answer
    }

    /// The call by which a run releases the hold of `task`, the revision of the hold as it stands.
    #[must_use]
    pub fn releases(&self, task: u64) -> Tool {
        Tool::Release { target: task, revision: live(&self.world, task).revisions.hold, again: None }
    }

    /// The call by which a run of `work` delegates a task for each step, a recipe and its words, each waiting for
    /// the one before it to end.
    #[must_use]
    pub fn delegates_in_order(&self, work: u64, steps: &[(&str, &str)]) -> Tool {
        let mut batch = Vec::new();
        for (at, (recipe, words)) in steps.iter().enumerate() {
            let Tool::Delegate { batch: one } = self.delegates(work, recipe, &[words], &[]) else {
                unreachable!("one task")
            };
            let mut member = one.into_vec().remove(0);
            if at > 0 {
                member.dependencies = Box::new([engine::Dependency::Batch(u32::try_from(at - 1).expect("few tasks"))]);
            }
            batch.push(member);
        }
        Tool::Delegate { batch: batch.into() }
    }
}
