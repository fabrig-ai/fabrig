//! A delegating run's calls as a story makes them while its run is live: a call from a run a script left
//! unanswered, and the delegations that reach past a run's own: onward, in order, dearer than it may spend.
use crate::D;
use crate::agents::live;
use jig_domain_tasks as tasks;
use temper_engine_domain::{self as engine, CallAnswer, Tool};

const CHECKED_WAYS: &[u8] = b"offer = ['checked']\n";
const CHECKED_WAY: &[u8] = br"
headline = 'Checked'
start = 'director'
[tasks.director]
executor = { agent = 'director' }
delegates = { check = {}, respond = {} }
[tasks.check]
executor = { agent = 'director' }
contract = 'verdict'
[tasks.respond]
executor = { agent = 'director' }
";
const DIRECTOR: &[u8] = b"+++\nsettings = 'chat'\n+++\nOwn the work you are given.\n";

/// The way of the project whose director delegates a check and what follows it.
pub const CHECKED: crate::Way = crate::Way::project("checked");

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

    /// `delegates`, where each task may itself delegate `onward` tasks of the same kind, one level down.
    #[must_use]
    pub fn delegates_onward(&self, work: u64, recipe: &str, words: &[&str], onward: u32) -> Tool {
        let kind = self.kind_of(work);
        let tools = live(&self.world, work).authority.tools;
        self.reshaped(work, recipe, words, |_, member| {
            member.authority.tools = tools;
            member.authority.delegation = tasks::Delegation { kinds: Box::new([kind]), tasks: onward, depth: 1 };
        })
    }

    /// `delegates`, where each task may spend as many as `spends` says, in order.
    #[must_use]
    pub fn delegates_spending(&self, work: u64, recipe: &str, words: &[&str], spends: &[u64]) -> Tool {
        self.reshaped(work, recipe, words, |at, member| member.authority.budget.spend = spends[at])
    }

    /// The call by which a run of `work` delegates a task for each step, a recipe and its words, each waiting for
    /// the one before it to end.
    #[must_use]
    pub fn delegates_in_order(&self, work: u64, steps: &[(&str, &str)]) -> Tool {
        let mut batch = Vec::new();
        for (at, (recipe, words)) in steps.iter().enumerate() {
            let Tool::Delegate { batch: one } = self.delegates(work, recipe, &[words]) else {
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

    /// Add the project's way `CHECKED`, whose runs are as `DIRECTED`'s: a director delegates a check, which gives
    /// a verdict, and the tasks that respond to it and finish, which report.
    pub fn add_checked_way(&mut self) {
        self.add_way(&[
            (b".temper/ways.toml", CHECKED_WAYS),
            (b".temper/ways/checked.toml", CHECKED_WAY),
            (b".temper/charters/director.md", DIRECTOR),
        ]);
        self.script_as("director", "chat");
    }

    fn kind_of(&self, work: u64) -> tasks::AuthorityExecutor {
        let tasks::Executor::Agent { charter } = live(&self.world, work).executor() else {
            panic!("work {work} is not an agent's")
        };
        tasks::AuthorityExecutor::Charter(charter)
    }

    fn reshaped(&self, work: u64, recipe: &str, words: &[&str], shape: impl Fn(usize, &mut engine::Delegate)) -> Tool {
        let Tool::Delegate { batch } = self.delegates(work, recipe, words) else { unreachable!("a delegation") };
        let mut batch = batch.into_vec();
        for (at, member) in batch.iter_mut().enumerate() {
            shape(at, member);
        }
        Tool::Delegate { batch: batch.into() }
    }
}
