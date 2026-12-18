//! An open chat's replies: the turns its run says to its person, and the turns the engine keeps of them.
use crate::D;
use crate::agents::live;
use crate::{Key, Record};
use temper_engine_domain_world::protocol;

impl D {
    /// The chat's latest run says `words` to its person as its next turn, reading the words it was woken by, and the wait for it to settle. The run
    /// must be one a script left unanswered (`Act::Wait`); `report_run` ends it.
    pub fn chat_replies(&mut self, chat: u64, words: &str) {
        let row = live(&self.world, chat);
        let (attempt, read) = (row.attempt, row.inbox.last().map(|word| word.number));
        self.world.send(protocol::turn(crate::CHANNEL, chat, attempt, 1, 1, read, words.as_bytes()));
        self.run_until_quiet();
    }

    /// The replies the engine keeps of the task's turns, in the order the store holds them: the words of each.
    #[must_use]
    pub fn replies(&self, task: u64) -> Vec<Box<[u8]>> {
        self.world
            .store
            .rows
            .iter()
            .filter_map(|(key, row)| match (key, row) {
                (
                    Key::Core(_),
                    Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Turn(turn))),
                ) if turn.task == task => Some(turn.transcript.clone()),
                _ => None,
            })
            .collect()
    }
}
