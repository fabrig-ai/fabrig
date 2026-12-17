//! The terminal's needs cards share its project's watch (temper/docs/design/client/tui/pages/launchpad.md, 2).
use super::{
    Card, Filter, Inbox, Limits, ReadValue, Readable, Request, client, contract, object_read, position, release_card,
};
use crate::pages::needs::Project;
use skein_lib::{List, Map, Queue, Set};

#[derive(Clone, Debug)]
pub struct LaunchpadCard {
    cursor: contract::InboxCursor,
    requester: Option<u64>,
    requested: bool,
    pub(super) failed: bool,
}
impl LaunchpadCard {
    pub(in crate::pages) const fn cursor(&self) -> contract::InboxCursor {
        self.cursor
    }
    pub(super) const fn requested(&self) -> bool {
        self.requested
    }
    pub(super) const fn requester(&self) -> Option<u64> {
        self.requester
    }
}

impl Inbox {
    pub(in crate::pages) fn for_launchpad(project: &Project, first: u64, limits: &Limits) -> Self {
        let filter = Filter { project: Some(project.number), ..Filter::ALL };
        let mut inbox = Self::empty(filter, first, limits, true);
        inbox.entries = project.handle;
        inbox
    }

    pub(in crate::pages) const fn launchpad_total(&self) -> Option<u32> {
        self.launchpad_total
    }

    pub(in crate::pages) fn show_launchpad(
        &mut self,
        project: &Project,
        inbox: &contract::Inbox,
        out: &mut Queue<Request>,
    ) {
        self.launchpad_total = Some(inbox.cached_needs);
        self.known = true;
        self.answered[0] = true;
        self.rows.clone_from(&inbox.needs);
        let mut cursors = Set::with_capacity(inbox.needs.len());
        for row in &inbox.needs {
            cursors.insert(row.cursor).expect("launchpad cursors fit");
        }
        let old = core::mem::replace(&mut self.cards, List::with_capacity(self.window));
        let mut kept = Map::with_capacity(old.len());
        // Release dropped cards before admitting any new fallback reads.
        for card in old.into_boxed() {
            if let Some(origin) = &card.launchpad
                && cursors.contains(&origin.cursor)
            {
                kept.insert(origin.cursor, card).expect("retained launchpad cards fit");
            } else {
                self.pending.remove(&card.handle);
                release_card(&card, out);
            }
        }
        for row in &inbox.needs {
            let mut card = match kept.remove(&row.cursor) {
                Some(card) => card,
                None => {
                    Card::empty(row.card_key(), row.group(), row.project, position(row.object), None, self.allocate())
                }
            };
            let (mut requested, mut failed) = match &card.launchpad {
                Some(origin) => (origin.requested, origin.failed),
                None => (false, false),
            };
            if let Some(value) = card_value(row.card.as_ref()) {
                if self.pending.remove(&card.handle) {
                    client(out, jig_client::Event::Unwatch { handle: card.handle });
                }
                card.page = Some(value);
                card.withdraw_unread = false;
                failed = false;
            } else if row.card == Some(contract::Card::LeftOff)
                && !requested
                && let Some(read) = object_read(card.object)
            {
                requested = true;
                self.pending.insert(card.handle).expect("launchpad card reads fit");
                client(out, jig_client::Event::Read { handle: card.handle, read: Readable::Jig(read) });
            }
            let source = if let Some(part) = project.parts.get(&row.cursor)
                && let Some(requester) = &part.requester
            {
                Some(requester.task)
            } else {
                None
            };
            card.launchpad = Some(LaunchpadCard { cursor: row.cursor, requester: source, requested, failed });
            self.cards.push(card).expect("launchpad cards fit the watch window");
            self.read_whole(self.cards.len().checked_sub(1).expect("one card added"), out);
        }
    }
}

fn card_value(card: Option<&contract::Card>) -> Option<ReadValue> {
    Some(match card? {
        contract::Card::Words(value) => ReadValue::Words(value.clone()),
        contract::Card::Question(value) => ReadValue::Question(value.clone()),
        contract::Card::Proposal(value) => ReadValue::Proposal(value.clone()),
        contract::Card::Escalation(value) => ReadValue::Escalation(value.clone()),
        contract::Card::PersonTask(value) => ReadValue::PersonTask(value.clone()),
        contract::Card::Result(value) => ReadValue::Result(value.clone()),
        contract::Card::LeftOff => return None,
    })
}
