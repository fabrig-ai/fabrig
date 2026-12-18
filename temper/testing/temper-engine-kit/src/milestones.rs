//! A milestone's goals as their person starts them with the budget they allow, and the milestone's conclusion.
use crate::D;
use crate::agents::live;
use crate::palette::{HOME, Starts, Way};
use jig_domain_tasks as tasks;
use temper_engine_domain as engine;
use temper_engine_domain_forge as forge;
use temper_engine_domain_world::starting;

impl D {
    /// The person starts work in a way with the budget they are allowed, as `--as-allowed` does, under the
    /// milestone `into` where there is one: the task it starts, or the refusal's words.
    pub fn try_work_as_allowed(&mut self, way: &Way, words: &str, into: Option<u64>) -> Result<u64, String> {
        let Starts::StartWork { way: name } = way.starts else { panic!("a chat has no budget to allow") };
        let key = self.next_key();
        // Under a milestone, no way is named: the milestone's `gathers` chooses.
        let mut call = starting::call(into.is_none().then_some(name.as_bytes()));
        call.project = HOME;
        call.words = words.as_bytes().into();
        call.into = into;
        call.values.budget = Some(tasks::TemplateBudget::AsAllowed { cap: None });
        match starting::start(&mut self.world, key, call) {
            engine::ApplicationAnswer::Work(forge::WorkOutcome::Started { task, .. }) => {
                self.files.insert(task, Vec::new());
                self.projects.insert(task, HOME);
                Ok(task)
            }
            engine::ApplicationAnswer::Work(forge::WorkOutcome::Refused { words }) => {
                Err(String::from_utf8_lossy(&words).into_owned())
            }
            other => Err(format!("{other:?}")),
        }
    }

    /// Whether the milestone was concluded.
    #[must_use]
    pub fn is_concluded(&self, milestone: u64) -> bool {
        live(&self.world, milestone).concluded().is_some()
    }

    /// How many tasks the task may still delegate.
    #[must_use]
    pub fn delegation_room(&self, task: u64) -> u32 {
        live(&self.world, task).authority.delegation.tasks
    }

    /// Whether the task is asked for and funded by the milestone alone.
    #[must_use]
    pub fn is_funded_by(&self, task: u64, milestone: u64) -> bool {
        let row = live(&self.world, task);
        row.requester == tasks::Party::Task(milestone) && row.funder == tasks::Funder::Task(milestone)
    }
}
