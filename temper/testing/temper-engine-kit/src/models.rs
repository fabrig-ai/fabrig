//! The model and account a chat's person names when they start it, and the model and account its run was given.
use crate::palette::HOME;
use crate::{Ask, CHAT, D};
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_world::starting;

impl D {
    /// The person starts a chat naming a model and an account of their own, as the start form lets them: the chat,
    /// and the notices the start gave of what it ignored, in words.
    pub fn chat_on(&mut self, ask: Ask, model: Option<&str>, account: Option<u32>) -> (u64, Vec<String>) {
        let project = ask.project.unwrap_or(HOME);
        let key = self.next_key();
        let llm =
            engine::WorkLlm { model: model.map(|name| name.as_bytes().into()), effort: None, speed: None, account };
        let answer = starting::begin_chat(
            &mut self.world,
            key,
            engine::StartChat {
                project,
                words: ask.words.clone(),
                budget: ask.budget.map(tasks::TemplateBudget::Amount),
                deadline: None,
                llm: Some(llm),
                after: ask.after.clone().into(),
            },
        );
        let (task, _, ignored) = starting::started(answer, CHAT.name.as_bytes());
        self.files.insert(task, ask.files);
        self.projects.insert(task, project);
        (task, ignored.iter().map(|notice| String::from_utf8_lossy(notice).into_owned()).collect())
    }

    /// The model the task's run was given, by name.
    pub fn run_model(&mut self, task: u64) -> String {
        let run = self.assigned_run(task);
        String::from_utf8_lossy(&run.run.policy.model.name).into_owned()
    }

    /// The account the task's run is paid from.
    pub fn run_account(&mut self, task: u64) -> u32 {
        self.assigned_run(task).run.accounts.first().expect("the run's main account").account
    }

    fn assigned_run(&mut self, task: u64) -> engine::Assignment {
        self.run_until_quiet();
        self.world
            .assigned
            .iter()
            .rev()
            .find(|run| run.task == task)
            .cloned()
            .unwrap_or_else(|| panic!("task {task} was never assigned a run"))
    }
}
