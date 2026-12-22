//! What a person's asking chats keep about them: the lines a run keeps with its `remember` call (the person's page
//! lists them as notes: `notes.rs`), and the section of the brief that reads them back to the person's next asking
//! chat.
use crate::D;
use temper_engine_domain as engine;
use temper_engine_domain::{RememberAction, Tool};

/// A run's tool call keeping this line about its person.
#[must_use]
pub fn remember(words: &str) -> Tool {
    Tool::Remember { action: RememberAction::Add { text: words.as_bytes().into() } }
}

impl D {
    /// What the newest run of the task read of its brief's section of the lines kept about this person, none
    /// where its brief holds no such section.
    #[must_use]
    pub fn preferences(&self, task: u64) -> Option<String> {
        let mut runs = self.world.assigned[..self.agents.runs].iter().filter(|run| run.task == task);
        let text = runs.next_back()?.section(engine::charter::PREFERENCES_TITLE)?;
        Some(String::from_utf8_lossy(text).into_owned())
    }
}
