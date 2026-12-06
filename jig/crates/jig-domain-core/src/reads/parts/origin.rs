//! A work origin's private display words (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Key, Record, engine::store};
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::Map;

#[derive(Clone, Copy, Hash, Debug)]
pub(super) struct Source {
    pub(super) task: u64,
    pub(super) project: u32,
    pub(super) party: u64,
}

pub(super) enum Name {
    Known(Option<Box<[u8]>>),
    Read,
}

pub(crate) type Inputs = Map<u64, Option<Box<[u8]>>>;

impl Source {
    pub(super) fn name(self, core: &Core, inputs: &mut Inputs) -> Name {
        if let Some(row) = core.tasks.task(self.task) {
            if row.project != self.project
                || !row.flags.conversation
                || row.requester != tasks::Party::Person(self.party)
            {
                return Name::Known(None);
            }
            let _previous = inputs.insert(self.task, row.name.clone()).expect("at most one input per part row");
            return Name::Known(row.name.clone());
        }
        if let Some(row) = core.inbox.ended_chat(self.task) {
            if row.project != self.project || row.party != self.party {
                return Name::Known(None);
            }
            return Name::Known(row.chip.name.clone());
        }
        Name::Read
    }

    pub(super) const fn range(self) -> store::Range {
        store::Range::Record(Key::Tasks(tasks::Key::Summary(self.task)))
    }

    pub(super) fn retained_name(self, result: store::Answer) -> Option<Box<[u8]>> {
        let store::Answer::Rows(store::Rows::Records { records, more: false }) = result else { return None };
        if records.len() != 1 {
            return None;
        }
        let Some(Record::Tasks(tasks::Stored::Summary(row))) = records.into_iter().next() else { return None };
        if row.number != self.task
            || row.project != self.project
            || !row.flags.conversation
            || row.requester != tasks::Party::Person(self.party)
        {
            return None;
        }
        let name = row.name?;
        if jig_domain_contract::ops::task_name_rule(&name) != Ok(None) {
            return None;
        }
        Some(name)
    }
}

pub(crate) fn changed(inputs: &Inputs, row: &tasks::TaskRecord) -> bool {
    if let Some(before) = inputs.get(&row.number) { *before != row.name } else { false }
}
