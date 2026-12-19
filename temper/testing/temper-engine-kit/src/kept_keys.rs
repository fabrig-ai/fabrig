//! The owner's chat start, sent under a name of their own so that sending it again is a replay of the first, as the
//! tools do for a kept request, and the tasks that are live.
use crate::D;
use crate::palette::HOME;
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_world::starting;

impl D {
    /// The owner starts a chat in the home project under the key `request`, on the model named `model` where one
    /// is named, as the model picker's choice does: the task the engine answers. Sent again under the same key,
    /// the answer is the first one's.
    pub fn chat_under_key(&mut self, request: u8, model: Option<&str>, words: &str) -> u64 {
        let llm = model.map(|model| engine::WorkLlm {
            model: Some(model.as_bytes().into()),
            effort: None,
            speed: None,
            account: None,
        });
        let call = engine::StartChat {
            project: HOME,
            words: words.as_bytes().into(),
            budget: None,
            deadline: None,
            llm,
            after: Box::new([]),
        };
        let answer = starting::begin_chat(&mut self.world, request, call);
        let (task, ..) = starting::started(answer, b"chat");
        self.files.insert(task, Vec::new());
        self.projects.insert(task, HOME);
        self.run_until_quiet();
        task
    }

    /// How many tasks are live, of any kind.
    pub fn live_tasks(&self) -> usize {
        self.world
            .store
            .rows
            .values()
            .filter(|record| {
                matches!(record, engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(_))))
            })
            .count()
    }
}
