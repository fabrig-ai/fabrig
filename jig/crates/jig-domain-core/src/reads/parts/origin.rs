//! A work origin's private display words (jig/docs/design/domain/engine/peers.md, 5.2).

use crate::{Core, Key, Record, engine::store};
use alloc::boxed::Box;
use jig_domain_contract::recipes::ORIGIN_TITLE_BYTES;
use jig_domain_tasks as tasks;
use skein_lib::{
    Map,
    bytes::{copy_of, utf8_prefix},
    usize_of,
};

#[derive(Clone, Copy, Hash, Debug)]
pub(super) struct Source {
    pub(super) task: u64,
    pub(super) project: u32,
    pub(super) party: u64,
}

pub(super) enum Title {
    Known(Option<Box<[u8]>>),
    Read,
}

pub(crate) type Inputs = Map<u64, Box<[u8]>>;

pub(crate) fn bounded(title: &[u8]) -> &[u8] {
    utf8_prefix(title, usize_of(ORIGIN_TITLE_BYTES))
}

impl Source {
    pub(super) fn title(self, core: &Core, inputs: &mut Inputs) -> Title {
        if let Some(row) = core.tasks.task(self.task) {
            if row.project != self.project
                || !row.flags.conversation
                || row.requester != tasks::Party::Person(self.party)
            {
                return Title::Known(None);
            }
            let title = copy_of(bounded(row.title()));
            let _previous = inputs.insert(self.task, title.clone()).expect("at most one input per part row");
            return Title::Known(Some(title));
        }
        if let Some(row) = core.inbox.ended_chat(self.task) {
            if row.project != self.project || row.party != self.party {
                return Title::Known(None);
            }
            return Title::Known(row.origin_title.clone());
        }
        Title::Read
    }

    pub(super) const fn range(self) -> store::Range {
        store::Range::Record(Key::Tasks(tasks::Key::Summary(self.task)))
    }

    pub(super) fn retained_title(self, result: store::Answer) -> Option<Box<[u8]>> {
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
        if let Some(name) = &row.name
            && jig_domain_contract::ops::task_name_rule(name) != Ok(None)
        {
            return None;
        }
        let (title, _) = row.title();
        Some(copy_of(bounded(title)))
    }
}

pub(crate) fn changed(inputs: &Inputs, row: &tasks::TaskRecord) -> bool {
    if let Some(before) = inputs.get(&row.number) { before.as_ref() != bounded(row.title()) } else { false }
}
