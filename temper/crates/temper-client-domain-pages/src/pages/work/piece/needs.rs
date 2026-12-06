//! The open inbox group scoped to a piece's subtree (temper/docs/design/client/pages/piece.md, 3).
use super::{Flight, read};
use crate::pages::{self, Request, findings, inbox, needs};
use crate::{Address, address::Filter};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Handle, Readout, Told, contract as c};
use skein_lib::{List, Map, Queue, Wall, bytes::copy_of};

#[derive(Debug)]
pub struct Need {
    pub address: Address,
    pub card: inbox::Card,
    /// The subtree row's task, independent of the exact Answer key.
    pub task: u64,
    pub asker_title: Option<Box<[u8]>>,
    pub asked: Option<Wall>,
}
impl Need {
    /// Hand this to the existing short-question projection.
    #[must_use]
    pub const fn card(&self) -> needs::Need<'_> {
        needs::Need::Card(&self.card)
    }

    #[must_use]
    pub fn asker(&self) -> Option<u64> {
        let from = if let Some(c::ReadValue::Question(question)) = &self.card.page {
            question.from
        } else if let Some(c::ReadValue::PersonTask(person)) = &self.card.page {
            Some(person.requester)
        } else if let Some(c::ReadValue::Words(words)) = &self.card.page {
            Some(words.from)
        } else {
            match self.card.object {
                c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Task(task), .. }) => {
                    Some(c::Requester::Task(task))
                }
                c::ObjectKey::Proposal(c::ProposalKey { proposer: c::Proposer::Party(party), .. }) => {
                    Some(c::Requester::Person(party))
                }
                c::ObjectKey::Task(_)
                | c::ObjectKey::Question { .. }
                | c::ObjectKey::Escalation(_)
                | c::ObjectKey::Words { .. }
                | c::ObjectKey::PersonTask(_)
                | c::ObjectKey::Result(_)
                | c::ObjectKey::Note { .. } => None,
            }
        };
        match from {
            Some(c::Requester::Task(task)) => Some(task),
            Some(c::Requester::Person(_) | c::Requester::Deployment { .. }) => None,
            None => Some(self.task),
        }
    }
}

#[derive(Debug)]
pub(super) struct Needs {
    handle: Handle,
    reading: Flight,
    across: Map<c::ObjectKey, c::InboxEntry>,
    pending: Option<(u32, Handle)>,
    pub(super) rows: List<Need>,
}
impl Needs {
    pub(super) fn open(task: &c::Task, next: &mut u64, out: &mut Queue<Request>) -> Self {
        let mut needs = Self {
            handle: pages::handle(next),
            reading: Flight::Idle,
            across: Map::uncapped(),
            pending: None,
            rows: List::uncapped(),
        };
        needs.refresh(task, out);
        needs
    }
    pub(super) fn refresh(&mut self, task: &c::Task, out: &mut Queue<Request>) {
        if self.reading.begin() {
            self.page(task, None, out);
        }
    }
    fn page(&self, task: &c::Task, after: Option<c::Cursor>, out: &mut Queue<Request>) {
        read(
            self.handle,
            c::Read::Inbox {
                group: c::InboxReadGroup::Needs,
                project: Some(task.project),
                kind: None,
                goal: Some(task.chip.task),
                after,
            },
            out,
        );
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        pages::unwatch(self.handle, out);
        if let Some((_, handle)) = self.pending {
            pages::unwatch(handle, out);
        }
    }
    pub(super) fn told(&mut self, task: &c::Task, told: &Told, next: &mut u64, out: &mut Queue<Request>) -> bool {
        if let Told::Page { handle, page } = told {
            if *handle == self.handle && self.reading.active() {
                self.answered(task, page, next, out);
                return true;
            }
            if let Some((index, asked)) = self.pending
                && *handle == asked
            {
                self.pending = None;
                let need = self.rows.get_mut(index).expect("the pending card belongs to this joined group");
                if let Readout::Jig(c::ReadResult::Value(value)) = page
                    && card_matches(need.card.object, value)
                {
                    need.card.page = Some(value.clone());
                    need.asked = card_wall(value).or(need.asked);
                }
                self.read_cards(index.checked_add(1).expect("joined rows fit"), next, out);
                return true;
            }
        }
        false
    }
    fn answered(&mut self, task: &c::Task, page: &Readout, next: &mut u64, out: &mut Queue<Request>) {
        if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Inbox(page))) = page {
            for row in &page.rows {
                if row.shows_in(task.project) && c::InboxReadGroup::of(row.group()) == c::InboxReadGroup::Needs {
                    self.across.insert(row.card_key(), row.clone()).expect("scoped inbox rows fit");
                }
            }
            if let Some(after) = &page.after {
                self.page(task, Some(after.clone()), out);
                return;
            }
            if let Some((_, handle)) = self.pending.take() {
                pages::unwatch(handle, out);
            }
            self.join(task, page.cut);
            self.read_cards(0, next, out);
        }
        self.across = Map::uncapped();
        if self.reading.finish() {
            self.refresh(task, out);
        }
    }
    fn join(&mut self, task: &c::Task, cut: bool) {
        let mut previous = Map::uncapped();
        for row in &self.rows {
            previous.insert(row.card.object, row).expect("one card per need");
        }
        let mut joined = Map::uncapped();
        for (object, row) in &self.across {
            let Some(key) = findings::object_key(*object) else { continue };
            let address = needs::address_for(Filter { project: Some(task.project), ..Filter::ALL }, Some(key));
            let mut card = inbox::Card::from_row(row, self.handle);
            if card.page.is_none()
                && let Some(old) = previous.remove(object)
            {
                card.page.clone_from(&old.card.page);
            }
            let asked = match &card.page {
                Some(value) => card_wall(value).or(row.at),
                None => row.at,
            };
            let asker_title = if row.task_number() == task.chip.task {
                None
            } else {
                match &row.task {
                    c::TaskLink::Live(chip) | c::TaskLink::Retained { chip, .. } => Some(copy_of(chip.title.bytes())),
                    c::TaskLink::Stored { .. } => None,
                }
            };
            joined
                .insert((Reverse(asked), *object), Need { address, card, task: row.task_number(), asker_title, asked })
                .expect("one card per open need");
        }
        let mut rows = List::uncapped();
        if cut {
            for (_, row) in &previous {
                if !self.across.contains_key(&row.card.object) {
                    joined.insert((Reverse(row.asked), row.card.object), copy_need(row)).expect("partial needs fit");
                }
            }
        }
        while let Some((key, _)) = joined.first() {
            let key = *key;
            rows.push(joined.remove(&key).expect("first need present")).expect("joined open needs fit");
        }
        self.rows = rows;
    }
    pub(super) fn titles(&mut self, root: u64, tree: &[c::TreeRow], parts: &[super::Part]) {
        for need in self.rows.iter_mut() {
            let Some(asker) = need.asker() else {
                need.asker_title = None;
                continue;
            };
            if asker == root {
                need.asker_title = None;
            } else if asker != need.task || need.asker_title.is_none() {
                need.asker_title = match title(asker, tree, parts) {
                    Some(title) => Some(copy_of(title)),
                    None => None,
                };
            }
        }
    }
    fn read_cards(&mut self, first: u32, next: &mut u64, out: &mut Queue<Request>) {
        for index in first..self.rows.len() {
            let row = self.rows.get_mut(index).expect("joined need");
            // Every group refresh also refreshes short words (an open proposal can move).
            if let Some(read) = inbox::object_read(row.card.object) {
                let handle = pages::read(read, next, out);
                row.card.handle = handle;
                self.pending = Some((index, handle));
                return;
            }
        }
    }
}

fn title<'a>(asker: u64, tree: &'a [c::TreeRow], parts: &'a [super::Part]) -> Option<&'a [u8]> {
    for row in tree {
        if row.chip.task == asker {
            return Some(row.chip.title.bytes());
        }
    }
    for part in parts {
        if part.line.chip.task == asker {
            return Some(part.line.chip.title.bytes());
        }
    }
    None
}
fn copy_need(row: &Need) -> Need {
    Need {
        address: row.address.clone(),
        card: row.card.clone(),
        task: row.task,
        asker_title: row.asker_title.clone(),
        asked: row.asked,
    }
}
fn card_wall(value: &c::ReadValue) -> Option<Wall> {
    if let c::ReadValue::Question(row) = value {
        Some(row.since)
    } else if let c::ReadValue::PersonTask(row) = value {
        row.since
    } else if let c::ReadValue::Proposal(row) = value {
        Some(row.waiting.since)
    } else if let c::ReadValue::Escalation(row) = value {
        row.task.hold.as_ref()?.hold_wait_since
    } else if let c::ReadValue::Words(row) = value {
        Some(row.at)
    } else {
        None
    }
}
fn card_matches(key: c::ObjectKey, value: &c::ReadValue) -> bool {
    if let c::ReadValue::Question(row) = value {
        key == (c::ObjectKey::Question { task: row.task.task, message: row.message }) && row.ending.is_none()
    } else if let c::ReadValue::PersonTask(row) = value {
        key == c::ObjectKey::PersonTask(row.task.task)
    } else if let c::ReadValue::Proposal(row) = value {
        key == c::ObjectKey::Proposal(row.key)
    } else if let c::ReadValue::Escalation(row) = value {
        key == c::ObjectKey::Escalation(row.task.chip.task)
    } else if let c::ReadValue::Words(row) = value {
        key == (c::ObjectKey::Words { task: row.task, message: row.message })
    } else {
        false
    }
}
