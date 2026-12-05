//! The independent Start a chat fact (temper/docs/design/client/pages/home-to-begin.md, 1).
use super::{Chats, Request, asking, handle};
use jig_client::{Client, Handle, Latest, Readable, Readout, Told, contract as c};
use skein_lib::Queue;

#[derive(Debug)]
pub(super) enum ClosedStart {
    Waiting,
    Looking { handle: Handle, after: Option<c::Cursor> },
    Left,
    Done,
}

impl Chats {
    pub(in crate::pages) fn check_start(
        &mut self,
        enabled: bool,
        me: Option<&c::Me>,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        let Some(me) = me else { return };
        if !enabled {
            self.stop_start_check(out);
        } else if self.closed_start.is_none()
            && let Some(query) = &self.live_list.query
        {
            self.closed_start = Some(if !self.first {
                read(query, None, next, out)
            } else if let Some(page) = &self.page {
                consider(query, me, page, None, next, out)
            } else if self.page_answered {
                ClosedStart::Left
            } else {
                ClosedStart::Waiting
            });
        }
    }

    pub(super) fn stop_start_check(&mut self, out: &mut Queue<Request>) {
        if let Some(ClosedStart::Looking { handle, .. }) = self.closed_start.take() {
            out.push(Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }

    /// First answers are shared; a search continuation never changes the displayed page.
    pub(in crate::pages) fn start_told(
        &mut self,
        told: &Told,
        me: Option<&c::Me>,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        let (Some(state), Some(query), Some(me)) = (&self.closed_start, &self.live_list.query, me) else {
            return false;
        };
        if let ClosedStart::Done = state {
            return false;
        }
        let (handle, page) = match told {
            Told::Page { handle, page } => (*handle, Some(page)),
            Told::Ended { handle, .. } => (*handle, None),
            Told::Link { .. }
            | Told::Changed { .. }
            | Told::Text { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. } => return false,
        };
        let (continuation, after) = match state {
            ClosedStart::Looking { handle: held, after } if handle == *held => (true, after.as_ref()),
            ClosedStart::Looking { handle: held, .. } if handle == self.closed && self.first => {
                out.push(Request::Client(jig_client::Event::Unwatch { handle: *held }));
                (false, None)
            }
            ClosedStart::Waiting | ClosedStart::Left if handle == self.closed && self.first => (false, None),
            ClosedStart::Waiting | ClosedStart::Left | ClosedStart::Looking { .. } | ClosedStart::Done => return false,
        };
        self.closed_start = Some(if let Some(Readout::Jig(c::ReadResult::Value(c::ReadValue::Tasks(page)))) = page {
            consider(query, me, page, after, next, out)
        } else {
            ClosedStart::Left
        });
        continuation
    }

    pub(in crate::pages) fn started(&self, client: &Client, me: &c::Me, project: u32) -> Option<bool> {
        let Some(query) = &self.live_list.query else {
            // No chat template means no scoped query can be made.
            return jig_client::shapes::template(me, project, jig_client::shapes::CHAT).is_none().then_some(false);
        };
        if query.project != Some(project) || query.requester != Some(c::Requester::Person(me.party.number)) {
            return None;
        }
        if let Some(document) = client.document(self.live)
            && document.state != jig_client::State::Ended
            && document.too_large.is_none()
        {
            if let Some(Latest::Jig(c::Delivery::Tasks(tasks))) = document.latest
                && qualifies(tasks.rows.as_slice(), me, project)
            {
                return Some(true);
            }
            if let Some(live) = self.live(client)
                && qualifies(live.as_slice(), me, project)
            {
                return Some(true);
            }
        }
        match self.closed_start {
            Some(ClosedStart::Done) => Some(true),
            Some(ClosedStart::Left) if self.live_list.scan_settled() || self.too_large(client).is_some() => Some(false),
            Some(ClosedStart::Left | ClosedStart::Waiting | ClosedStart::Looking { .. }) | None => None,
        }
    }
}

fn qualifies(rows: &[c::TaskLine], me: &c::Me, project: u32) -> bool {
    for row in rows {
        if row.project == project
            && row.requester == c::Requester::Person(me.party.number)
            && !asking(me, project, &row.chip.executor)
        {
            return true;
        }
    }
    false
}

fn consider(
    query: &c::TaskQuery,
    me: &c::Me,
    page: &c::TaskPage,
    previous: Option<&c::Cursor>,
    next: &mut u64,
    out: &mut Queue<Request>,
) -> ClosedStart {
    let Some(project) = query.project else { return ClosedStart::Left };
    if qualifies(page.live.as_slice(), me, project) {
        return ClosedStart::Done;
    }
    if let c::EndedGroup::Rows { rows, after, .. } = &page.ended {
        if qualifies(rows.as_slice(), me, project) {
            return ClosedStart::Done;
        }
        if let Some(after) = after
            && Some(after) != previous
        {
            return read(query, Some(after.clone()), next, out);
        }
    }
    ClosedStart::Left
}

fn read(query: &c::TaskQuery, after: Option<c::Cursor>, next: &mut u64, out: &mut Queue<Request>) -> ClosedStart {
    let handle = handle(*next);
    *next = next.checked_add(1).expect("chat search handles fit");
    out.push(Request::Client(jig_client::Event::Read {
        handle,
        read: Readable::Jig(c::Read::Tasks {
            query: c::TaskQuery { phase: Some(c::PhaseClass::Ended), order: c::QueryOrder::Ended, ..query.clone() },
            live: None,
            ended: after.clone(),
        }),
    }));
    ClosedStart::Looking { handle, after }
}
