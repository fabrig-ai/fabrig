//! A task's activity as its page reads it: the words people and runs put to it, whole as they were sent.
use crate::D;
use crate::palette::HOME;
use jig_domain_core::documents::{InboxObject, TaskLink};
use jig_domain_core::reads::{Answer, Filter, Group, PageRow, Read};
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

    /// The chats whose replies wait unread in their person's inbox, as its page reads them, newest first.
    pub fn chats_replied(&mut self) -> Vec<u64> {
        let page = self.world.party_read(Read::Inbox {
            group: Group::Replies,
            filter: Filter { project: Some(HOME), goal: None },
            from: None,
        });
        let Answer::Page(page) = page else { panic!("the replies are no page: {page:?}") };
        page.rows
            .iter()
            .map(|row| {
                let PageRow::Inbox(entry) = row else {
                    panic!("the replies hold a row that is no inbox entry: {row:?}")
                };
                assert!(matches!(entry.object, InboxObject::Reply { .. }), "a reply entry: {:?}", entry.object);
                match &entry.task {
                    TaskLink::Live(chip) | TaskLink::Retained { chip, .. } => chip.number,
                    TaskLink::Stored { number, .. } => *number,
                }
            })
            .collect()
    }
}
