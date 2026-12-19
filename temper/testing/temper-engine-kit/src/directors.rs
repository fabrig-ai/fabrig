//! A delegating run's tree: the project way whose runs delegate, the call a run makes to delegate to the tasks
//! below it, what a task heard of its hold and of those tasks' results.
use crate::D;
use crate::agents::live;
use jig_domain_tasks as tasks;
use temper_engine_domain::{self as engine, Record};
use temper_engine_domain_world::fixtures::report_delegate;

/// What a task's journal says it heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    /// Its hold was decided: released.
    Decided,
    /// The task below it, by number, ended and told it so.
    Result(u64),
}

const DIRECTED_WAY: &[u8] = br"
headline = 'Directed'
start = 'director'
[tasks.director]
executor = { agent = 'director' }
delegates = { owner = {} }
[tasks.owner]
executor = { agent = 'director' }
delegates = { report = {} }
[tasks.report]
executor = { agent = 'director' }
";
const WAYS: &[u8] = b"offer = ['directed', 'checked']\n";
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

/// The way of the project whose runs delegate: a director, its owners and the reports below them.
pub const DIRECTED: crate::Way = crate::Way::project("directed");
/// The way of the project whose director delegates a check, which gives a verdict, and the tasks that respond to
/// it and finish, which report.
pub const CHECKED: crate::Way = crate::Way::project("checked");

impl D {
    /// Add the project's ways `DIRECTED` and `CHECKED`. Their charter acts as a chat's does: it ends with a report
    /// unless a test scripts it.
    pub fn add_directing_ways(&mut self) {
        self.add_way(&[
            (b".temper/ways.toml", WAYS),
            (b".temper/ways/directed.toml", DIRECTED_WAY),
            (b".temper/ways/checked.toml", CHECKED_WAY),
            (b".temper/charters/director.md", DIRECTOR),
        ]);
        self.script_as("director", "chat");
    }

    /// The call by which a run of the work `work` delegates a task of the way's recipe `recipe` for each of
    /// these words, in order. The tasks may only report. Each may spend as many as `spends` says, in order: the
    /// tasks past its end spend as the recipe has them.
    #[must_use]
    pub fn delegates(&self, work: u64, recipe: &str, words: &[&str], spends: &[u64]) -> engine::Tool {
        let recipes = jig_domain_core::test_access::core(self.world.root.test_engine());
        let found = recipes.work(work).expect("a work with recipes");
        let recipe = found.named(recipe.as_bytes()).expect("a recipe of the work");
        let tasks::Executor::Agent { charter } = live(&self.world, work).executor() else {
            panic!("work {work} is not an agent's")
        };
        let batch = words
            .iter()
            .enumerate()
            .map(|(at, words)| {
                let mut member = report_delegate(words.as_bytes(), Box::new([]));
                member.recipe = Some(recipe.name.clone());
                member.charter = recipe.charter_ref(&found.name);
                member.executor = tasks::Executor::Agent { charter };
                member.contract = recipe.template.contract.clone();
                member.flags = recipe.template.flags;
                member.label = recipe.template.label;
                member.tracked = recipe.template.tracked;
                member.wake = recipe.template.wake;
                member.authority.tools = tasks::Tools(0);
                if let Some(spend) = spends.get(at) {
                    member.authority.budget.spend = *spend;
                }
                member
            })
            .collect();
        engine::Tool::Delegate { batch }
    }

    /// Like `delegates`, but the delegated tasks may run `onward` tasks of their own under the same charter.
    #[must_use]
    pub fn delegates_onward(&self, work: u64, recipe: &str, words: &[&str], onward: u32) -> engine::Tool {
        let run = live(&self.world, work);
        let tasks::Executor::Agent { charter } = run.executor() else { panic!("work {work} is not an agent's") };
        let engine::Tool::Delegate { batch } = self.delegates(work, recipe, words, &[]) else {
            unreachable!("a delegation")
        };
        let mut batch = batch.into_vec();
        for member in &mut batch {
            member.authority.tools = run.authority.tools;
            member.authority.delegation = tasks::Delegation {
                kinds: Box::new([tasks::AuthorityExecutor::Charter(charter)]),
                tasks: onward,
                depth: 1,
            };
        }
        engine::Tool::Delegate { batch: batch.into() }
    }

    /// What the task heard of its holds and its delegates' results, in the order of its journal.
    #[must_use]
    pub fn heard(&self, task: u64) -> Vec<Heard> {
        let mut lines: Vec<_> = self
            .world
            .store
            .rows
            .values()
            .filter_map(|record| match record {
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Activity(row))) if row.task == task => {
                    Some(row)
                }
                _ => None,
            })
            .collect();
        lines.sort_by_key(|row| row.position);
        lines
            .into_iter()
            .filter_map(|row| match &row.line {
                tasks::Line::Decided { .. } => Some(Heard::Decided),
                tasks::Line::Heard(word) if matches!(word.kind, tasks::MessageKind::Result(_)) => match word.from {
                    tasks::Party::Task(from) => Some(Heard::Result(from)),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}
