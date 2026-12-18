//! A task's activity as its page reads it: the words people and runs put to it, whole as they were sent.
use crate::D;
use jig_domain_core::reads::{Answer, PageRow, Read};
use jig_domain_tasks as tasks;

impl D {
    /// The words of the task's activity as its page reads them, newest first: the messages sent to it, the
    /// answers and the results it heard, each whole.
    pub fn activity_words(&mut self, task: u64) -> Vec<Box<[u8]>> {
        let Answer::Page(page) = self.world.party_read(Read::Activity { task, before: None }) else {
            panic!("task {task}'s activity is no page")
        };
        page.rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Activity { line, .. } => match &line.line {
                    tasks::Line::Words { words, .. } => Some(words.clone()),
                    tasks::Line::Heard(word) => Some(word.words.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}
