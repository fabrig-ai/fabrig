//! A run's question to its person as a card: the call by which a run delegates the question to the person its
//! tree's requester is, who answers it in Needs you.
use crate::D;
use crate::agents::live;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_world::fixtures::report_delegate;

impl D {
    /// The call by which the run of `task` puts these words to the person who asked its tree, as a card whose
    /// result is their report: the question and its choices, in the words a person reads.
    #[must_use]
    pub fn person_card(&self, task: u64, words: &str) -> engine::Tool {
        let root = live(&self.world, task).root;
        let tasks::Party::Person(person) = live(&self.world, root).requester else {
            panic!("task {task}'s tree has no person to ask")
        };
        let mut card = report_delegate(words.as_bytes(), Box::new([]));
        card.executor = tasks::Executor::Person(tasks::PersonAddress::Person(person));
        card.contract = tasks::Contract::Report { words: tasks::REPORT_FLOOR };
        card.authority.tools = tasks::Tools(0);
        card.authority.budget.spend = 1;
        engine::Tool::Delegate { batch: Box::new([card]) }
    }
}
