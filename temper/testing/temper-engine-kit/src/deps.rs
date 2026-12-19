//! A person's amendment of what a task waits on, seen with its refusal.
use crate::D;
use crate::agents::live;
use crate::palette::HOME;
use jig_domain_contract::ops::party::Amendment;
use jig_domain_contract::ops::{Amending, Op};
use jig_domain_contract::requests::ApplicationScope;
use jig_domain_tasks as tasks;

impl D {
    /// The owner sets what `task` waits on to exactly `dependencies`, as they do in amending it, and the wait for
    /// the outcome: the refusal's words where the amendment was refused. A dependency left out is removed.
    pub fn try_depend(&mut self, task: u64, dependencies: &[u64]) -> Result<(), String> {
        let revision = live(&self.world, task).revisions.spec;
        let amendment = Amendment {
            name: None,
            tracked: None,
            addressed: None,
            instructions: None,
            spec: None,
            wake: None,
            dependencies: Some(dependencies.into()),
            authority: None,
            llm: None,
            reason: b"Wait for the prerequisites".as_slice().into(),
            cadence: None,
        };
        let change = Amending::People { amendment: Box::new(amendment), release: None };
        let project = self.projects.get(&task).copied().unwrap_or(HOME);
        let sign_in = self.world.signed_in.expect("deployment owner signed in");
        self.act_in(sign_in, ApplicationScope::Project(project), Op::Amend { task, revision, change }).map(|_| ())
    }

    /// The run of `task` that a script left unanswered (`Act::Wait`) reports, as a chat's does by default, and
    /// the wait for it to settle: a task with a dependency still to be met is kept by it.
    pub fn report_run(&mut self, task: u64) {
        let row = live(&self.world, task);
        let attempt = row.attempt;
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task && run.attempt == attempt)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} has no run to report"));
        self.finish(&run, tasks::TaskResult::Report { raised: Box::new([]), words: b"Done".as_slice().into() });
        self.run_until_quiet();
    }
}
