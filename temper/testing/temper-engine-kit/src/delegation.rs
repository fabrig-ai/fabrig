//! A delegating run's calls as a story makes them while its run is live: a call from a run a script left
//! unanswered, one the engine refuses in words, the goal and change tools a goal calls, and the delegations that
//! reach past a run's own: in order.
use crate::agents::live;
use crate::{CHANNEL, D, TICKS};
use temper_engine_domain::{self as engine, CallAnswer, Tool};

/// A member of a start that only a standing role may name.
#[derive(Clone, Copy, Debug)]
pub enum RoleMember {
    /// The way to start in.
    Way(&'static str),
    Ci,
    UpToDate,
    Approvals,
}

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

    /// The run of `task` that a script left unanswered makes this call, which the engine refuses: the words it
    /// refuses in, and that it made no task.
    pub fn refused_call_from(&mut self, task: u64, tool: Tool) -> String {
        let attempt = live(&self.world, task).attempt;
        let run = self.world.assigned[..self.agents.runs]
            .iter()
            .rev()
            .find(|run| run.task == task && run.attempt == attempt)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} has no run to call from"));
        let delegates = live(&self.world, task).delegates.clone();
        let completion = live(&self.world, task).turn() + 1;
        let number = self.call_number();
        let call = engine::Call { completion, position: 1, tool };
        let before = self.world.call_errors.len();
        let event = self.world.protocol.call(CHANNEL, run.task, run.attempt, number, call);
        self.world.send(event);
        for _ in 0..TICKS {
            self.world.tick();
            if let Some(error) = self.world.call_errors.get(before) {
                let words = String::from_utf8_lossy(&error.text).into_owned();
                assert_eq!(live(&self.world, task).delegates, delegates, "the refused call made no task");
                return words;
            }
        }
        panic!("the call was not refused; answers {:?}", self.world.answers);
    }

    /// `tool`, a goal's or a change's, where it also names `member` of the work it starts: a member only a standing
    /// role may name.
    #[must_use]
    pub fn naming(member: RoleMember, tool: Tool) -> Tool {
        let name = |work: &mut engine::RoleWork| match member {
            RoleMember::Way(way) => work.way = Some(way.as_bytes().into()),
            RoleMember::Ci => work.ci = Some(false),
            RoleMember::UpToDate => work.up_to_date = Some(true),
            RoleMember::Approvals => work.approvals = Some(Box::new([])),
        };
        match tool {
            Tool::Goal { mut work, words, recipe, advisor, agree } => {
                name(&mut work);
                Tool::Goal { work, words, recipe, advisor, agree }
            }
            Tool::Change { mut changes } => {
                for change in &mut changes {
                    name(&mut change.work);
                }
                Tool::Change { changes }
            }
            other => panic!("a goal or a change names no member of a role's start: {other:?}"),
        }
    }

    /// The call by which a run of a work's goal starts a goal in the recipe `recipe` of its way, the way's only
    /// one where it names none, or, as `advisor`, a plain task of the work that reads and answers and delegates
    /// nothing.
    #[must_use]
    pub fn starts_goal(words: &str, recipe: Option<&str>, advisor: bool) -> Tool {
        Tool::Goal {
            work: engine::RoleWork::default(),
            words: words.as_bytes().into(),
            recipe: recipe.map(|name| name.as_bytes().into()),
            advisor,
            agree: false,
        }
    }

    /// The call by which a run of a work's goal makes changes by its `change` tool, in the work's only change
    /// recipe: each named, with its words and the names of the changes of the same call it waits for.
    #[must_use]
    pub fn makes_changes(changes: &[(&str, &str, &[&str])]) -> Tool {
        let changes = changes
            .iter()
            .map(|(name, words, after)| engine::ChangeCall {
                name: Some(name.as_bytes().into()),
                after: after.iter().map(|name| engine::ChangeAfter::Name(name.as_bytes().into())).collect(),
                ..engine::ChangeCall::words(words.as_bytes().into(), None)
            })
            .collect();
        Tool::Change { changes }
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
