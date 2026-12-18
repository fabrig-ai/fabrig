//! A run asks a person to choose or to say, as a goal asks its person a question: the task it delegates to them,
//! the person's answer to it, and what the asker is told of the result.
use crate::agents::live;
use crate::{D, Person};
use jig_domain_contract::ops::Op;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain::Tool;
use temper_engine_domain_world::fixtures;

/// Whom the run asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whom {
    /// The deployment's owner.
    Owner,
    /// This person, whatever their role.
    Person(Person),
    /// The people of the project's role of this number.
    Role(u32),
}

/// What the run asks of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wanted {
    /// One of these codes, with a reason of at most `reason` bytes.
    Choice { codes: &'static [u32], reason: u32 },
    /// Words of at most this many bytes.
    Words(u32),
}

/// A result a run was handed of a task it asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Heard {
    /// The task whose result it is.
    pub from: u64,
    /// The code the person chose, where the result is a choice.
    pub code: Option<u32>,
    pub words: Box<[u8]>,
}

impl D {
    /// The tool call by which a run asks `whom` for `wanted`, in these words.
    pub fn ask_call(&mut self, whom: Whom, question: &str, wanted: Wanted) -> Tool {
        let address = match whom {
            Whom::Owner => tasks::PersonAddress::Person(self.owner().party),
            Whom::Person(person) => tasks::PersonAddress::Person(person.party),
            Whom::Role(role) => tasks::PersonAddress::Role(role),
        };
        let contract = match wanted {
            Wanted::Choice { codes, reason } => tasks::Contract::Verdict {
                choices: codes
                    .iter()
                    .map(|code| tasks::Verdict { code: *code, words: reason, followups: 0, fields: Box::new([]) })
                    .collect(),
            },
            Wanted::Words(words) => tasks::Contract::Report { words },
        };
        let mut child = fixtures::report_delegate(question.as_bytes(), Box::new([]));
        child.executor = tasks::Executor::Person(address);
        child.contract = contract;
        child.authority.tools = tasks::Tools(0);
        child.authority.budget.spend = 0;
        child.wake = None;
        Tool::Delegate { batch: Box::new([child]) }
    }

    /// The owner answers the person's task by this choice, as its page does: the refusal's words come back where
    /// the answer does not fit the task.
    pub fn answer_choice(&mut self, task: u64, code: u32, words: &[u8]) -> Result<(), String> {
        let result = people::PersonResult::Verdict { code, words: words.into() };
        self.answer_person(task, result)
    }

    /// The owner answers the person's task in words.
    pub fn answer_words(&mut self, task: u64, words: &[u8]) -> Result<(), String> {
        self.answer_person(task, people::PersonResult::Report { words: words.into() })
    }

    fn answer_person(&mut self, task: u64, result: people::PersonResult) -> Result<(), String> {
        let revision = live(&self.world, task).revisions.person;
        self.act_home(Op::AnswerPerson { task, revision, result })?;
        self.run_until_quiet();
        Ok(())
    }

    /// The choice the person's task ended with, once it has: its code and reason.
    #[must_use]
    pub fn chosen(&self, task: u64) -> Option<(u32, Box<[u8]>)> {
        match self.ended_result(task)? {
            tasks::TaskResult::Verdict { code, words, .. } => Some((*code, words.clone())),
            _ => None,
        }
    }

    /// The words the person's task ended with, once it has.
    #[must_use]
    pub fn said(&self, task: u64) -> Option<Box<[u8]>> {
        match self.ended_result(task)? {
            tasks::TaskResult::Report { words, .. } => Some(words.clone()),
            _ => None,
        }
    }

    fn ended_result(&self, task: u64) -> Option<&tasks::TaskResult> {
        let key = engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(task)));
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
            self.world.store.rows.get(&key)
        else {
            return None;
        };
        match &row.phase {
            tasks::Phase::Ended(tasks::Ending::Done(result)) => Some(result),
            _ => None,
        }
    }

    /// The results the runs of `task` were handed of the tasks they asked, in order.
    #[must_use]
    pub fn results_heard(&self, task: u64) -> Vec<Heard> {
        let runs = self.world.assigned.iter().filter(|run| run.task == task);
        runs.flat_map(|run| run.messages.iter())
            .filter_map(|word| {
                let tasks::Party::Task(from) = word.from else { return None };
                match word.kind {
                    tasks::MessageKind::Result(tasks::ResultKind::Verdict { code, .. }) => {
                        Some(Heard { from, code: Some(code), words: word.words.clone() })
                    }
                    tasks::MessageKind::Result(_) => Some(Heard { from, code: None, words: word.words.clone() }),
                    _ => None,
                }
            })
            .collect()
    }

    /// The tasks a task waits for, as it was made to.
    #[must_use]
    pub fn waits_on(&self, task: u64) -> Vec<u64> {
        live(&self.world, task).dependencies.to_vec()
    }

    /// Whether the task is live and waiting for its dependencies.
    #[must_use]
    pub fn is_waiting(&self, task: u64) -> bool {
        matches!(live(&self.world, task).phase, tasks::Phase::Waiting)
    }

    /// The task is live.
    #[must_use]
    pub fn is_live(&self, task: u64) -> bool {
        self.world.store.rows.contains_key(&engine::Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task))))
    }

    /// The tasks a live task has delegated and not ended.
    #[must_use]
    pub fn delegates_of(&self, task: u64) -> Vec<u64> {
        live(&self.world, task).delegates.to_vec()
    }
}
