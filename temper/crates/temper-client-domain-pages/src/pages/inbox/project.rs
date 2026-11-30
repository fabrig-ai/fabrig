//! Home's inbox rows come from the project's needs watch (temper/docs/design/client/pages/needs-you-state.md, 1).
use super::{
    Card, Filter, Inbox, Limits, ReadValue, Readable, Request, client, contract, object_read, position, release_card,
};
use crate::pages::needs::Project;
use skein_lib::{List, Map, Queue, Set};

/// A watch-fed card's origin; even a row with no decoded part is not read for its lineage.
#[derive(Clone, Debug)]
#[expect(clippy::partial_pub_fields, reason = "only the decoded need part is drawn")]
pub struct FromProject {
    pub part: Option<temper_client_protocol_wire::v1::NeedPart>,
    cursor: contract::InboxCursor,
    requested: bool,
}
impl FromProject {
    pub(super) const fn requested(&self) -> bool {
        self.requested
    }
}

impl Inbox {
    pub(in crate::pages) fn for_project(project: &Project, first: u64, limits: &Limits) -> Self {
        let filter = Filter { project: Some(project.number), kind: None, goal: None };
        let mut inbox = Self::empty(filter, first, limits, true);
        inbox.entries = project.handle;
        inbox
    }
    #[must_use]
    pub const fn project_total(&self) -> Option<u32> {
        self.project_total
    }
    pub(in crate::pages) fn show_project(
        &mut self,
        project: &Project,
        inbox: &contract::Inbox,
        out: &mut Queue<Request>,
    ) {
        self.project_total = Some(inbox.cached_needs);
        self.known = true;
        self.answered[0] = true;
        self.rows = inbox.needs.clone();
        let mut cursors = Set::with_capacity(inbox.needs.len());
        for row in &inbox.needs {
            cursors.insert(row.cursor).expect("project cursors fit");
        }
        let old = core::mem::replace(&mut self.cards, List::with_capacity(self.window));
        let mut kept = Map::with_capacity(old.len());
        // Free dropped rows' read slots before admitting the new rows' fallbacks.
        for card in old.into_boxed() {
            if let Some(from) = &card.from_project
                && cursors.contains(&from.cursor)
            {
                kept.insert(from.cursor, card).expect("old cards fit");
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
            let mut requested = match &card.from_project {
                Some(from) => from.requested,
                None => false,
            };
            if let Some(value) = card_value(row.card.as_ref()) {
                // A delivered card supersedes an in-flight fallback, but doesn't allow another fallback
                // while the same row shows.
                if self.pending.remove(&card.handle) {
                    client(out, jig_client::Event::Unwatch { handle: card.handle });
                }
                card.page = Some(value);
                card.withdraw_unread = false;
            } else if row.card == Some(contract::Card::LeftOff)
                && !requested
                && let Some(read) = object_read(card.object)
            {
                requested = true;
                self.pending.insert(card.handle).expect("project card reads fit");
                client(out, jig_client::Event::Read { handle: card.handle, read: Readable::Jig(read) });
            }
            card.from_project =
                Some(FromProject { part: project.parts.get(&row.cursor).cloned(), cursor: row.cursor, requested });
            self.cards.push(card).expect("project cards fit the window");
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
