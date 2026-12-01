//! Full lines for a gathering's parts ask (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{
    Core, Limits, documents,
    reads::{Row, vocabulary::row_owner},
};
use core::cmp::Reverse;
use jig_domain_contract::parts::{DELEGATE_LINES, RelatedTask, TaskFacts, TaskLine};
use skein_lib::{List, Map, Wall};

/// The ended index pages in task number order. Keep only the best candidates
/// by end wall and number, not a full line for every ended delegate.
#[derive(Hash, Debug)]
pub(super) struct Ended {
    lines: Map<(Reverse<Wall>, u64), TaskLine>,
}

fn capacity() -> u32 {
    u32::try_from(DELEGATE_LINES).expect("bounded delegate line count")
}

impl Ended {
    pub(super) fn new() -> Self {
        Self { lines: Map::with_capacity(capacity()) }
    }

    pub(super) fn consider(&mut self, core: &Core, limits: &Limits, party: u64, child: &RelatedTask, row: &Row) {
        let key = (Reverse(child.ended_at.expect("ended delegate wall")), child.number);
        let evict = if self.lines.len() == capacity() {
            let (&last, _) = self.lines.last().expect("full ended lines");
            if key >= last {
                return;
            }
            Some(last)
        } else {
            None
        };
        let line = if let Some(owner) = row_owner(row) {
            documents::task_line(core, limits, party, owner, row.ended_read)
        } else {
            let summary = row.summary.as_ref().expect("accepted ended delegate");
            documents::task_line_from_summary(core, limits, party, summary)
        };
        let Ok(line) = line else { return };
        if let Some(last) = evict {
            drop(self.lines.remove(&last));
        }
        self.lines.insert(key, line).expect("bounded ended line candidates");
    }

    pub(super) fn finish(self, core: &Core, limits: &Limits, party: u64, facts: &mut TaskFacts) {
        let mut ended = self.lines;
        let mut lines = List::with_capacity(capacity());
        for child in facts.delegates.iter().take(DELEGATE_LINES) {
            let line = if let Some(wall) = child.ended_at {
                ended.remove(&(Reverse(wall), child.number))
            } else if let Some(row) = core.tasks.task(child.number) {
                documents::task_line(core, limits, party, row, None).ok()
            } else {
                None
            };
            if let Some(line) = line {
                lines.push(line).expect("one line per selected delegate");
            }
        }
        facts.delegate_lines = lines;
    }
}
