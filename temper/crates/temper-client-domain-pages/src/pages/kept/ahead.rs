//! Read ahead from the launchpad (temper/docs/design/client/tui/pages/kept-chats.md, 2).
use super::{Row, RowState, Store, line};
use crate::{
    Address, Limits,
    limits::KeptChats,
    owner::Owner,
    pages::{Pages, Request, Routing, activity, chat, chats, launchpad},
};
use alloc::boxed::Box;
use jig_client::{
    Client, Handle, Link, Readable, Readout, contract as c,
    thread::{Kept, Thread, window::End},
};
use skein_lib::{Env, List, Map, Wall};

// Reserved by the root, never lent to a page. An abandoned read retains its
// client slot until terminal; the scheduler cannot reuse this handle before then.
const HANDLE: Handle = Handle { asker: Owner::Pages.asker(), number: u64::MAX.saturating_sub(1) };

#[derive(Debug)]
pub(super) struct Ahead {
    current: Option<Box<Filling>>,
    blocked: Map<u64, Blocked>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blocked {
    // Unavailable windows are not tried repeatedly during one showing.
    Skipped,
    // A close can succeed before its row leaves the live list.
    Closed { project: u32 },
}

#[derive(Debug)]
struct Filling {
    thread: Thread,
    row: Row,
    kind: Kind,
    next: Option<c::Read>,
}

#[derive(Debug)]
enum Kind {
    New { pages: u32 },
    Refresh { previous: Option<RowState> },
}

impl Ahead {
    pub(super) const fn new() -> Self {
        Self { current: None, blocked: Map::with_capacity(u32::MAX) }
    }

    pub(super) fn shown(&mut self) {
        let mut closed = Map::uncapped();
        for (task, blocked) in &self.blocked {
            match blocked {
                Blocked::Skipped => {}
                Blocked::Closed { .. } => {
                    closed.insert(*task, *blocked).expect("closed chats fit");
                }
            }
        }
        self.blocked = closed;
    }

    pub(super) fn take(&mut self, task: u64) -> Option<Kept> {
        if self.current.as_ref()?.thread.task != task {
            return None;
        }
        let filling = self.current.take()?;
        let window = filling.thread.keep();
        (window.weight() != 0).then_some(window)
    }

    pub(super) fn retain_listed(&mut self, project: u32, rows: &List<c::TaskLine>) {
        if let Some(filling) = &self.current
            && filling.row.project == Some(project)
            && !listed_open(rows, filling.thread.task)
        {
            self.current = None;
        }
        let mut retained = Map::uncapped();
        for (task, blocked) in &self.blocked {
            let retain = match blocked {
                Blocked::Skipped => listed_open(rows, *task),
                Blocked::Closed { project: closed } => *closed != project || listed_open(rows, *task),
            };
            if retain {
                retained.insert(*task, *blocked).expect("blocked chats fit");
            }
        }
        self.blocked = retained;
    }

    fn skip(&mut self, task: u64) {
        self.blocked.insert(task, Blocked::Skipped).expect("skipped chats fit");
    }

    pub(super) fn close(&mut self, task: u64, project: u32) {
        if let Some(filling) = &self.current
            && filling.thread.task == task
        {
            self.current = None;
        }
        self.blocked.insert(task, Blocked::Closed { project }).expect("closed chats fit");
    }
}

impl Filling {
    fn new(store: &mut Store, candidate: Candidate, limits: &Limits, thinking: bool) -> Self {
        let task = candidate.task;
        let (window, kind) = match store.take(task) {
            Some((window, previous)) => (Some(window), Kind::Refresh { previous }),
            None => (None, Kind::New { pages: 0 }),
        };
        let mut thread = chat::conversation_thread(task, limits, thinking, window);
        let next = match kind {
            Kind::New { .. } => thread.latest(),
            Kind::Refresh { .. } => thread.catch_up(),
        };
        Self { thread, row: candidate.row, kind, next }
    }

    fn page(&mut self, page: c::ActivityPage, limits: KeptChats) {
        let next = self.thread.page(page);
        self.next = match &mut self.kind {
            Kind::Refresh { .. } => next,
            Kind::New { pages } => {
                *pages = pages.saturating_add(1);
                if *pages >= limits.ahead_pages || self.thread.lines.edges.reaches(End::After) || self.heavy(limits) {
                    None
                } else {
                    self.thread.older()
                }
            }
        };
    }

    fn heavy(&self, limits: KeptChats) -> bool {
        let mut weight = 0_u64;
        for row in &self.thread.lines.rows {
            weight = weight.saturating_add(row.weight());
            if weight >= limits.ahead_bytes {
                return true;
            }
        }
        false
    }

    fn keep(self, store: &mut Store, limits: KeptChats, complete: bool) {
        let task = self.thread.task;
        let mut row = self.row;
        if !complete {
            row.state = match self.kind {
                Kind::New { .. } => None,
                Kind::Refresh { previous } => previous,
            };
        }
        let window = self.thread.keep();
        store.insert(task, window, row, limits);
        if !complete || store.entry(task).is_none() {
            store.ahead.skip(task);
        }
    }
}

/// Accept the root's terminal, even while the launchpad is away.
pub(in crate::pages) fn answered(pages: &mut Pages, client: &Client, page: Readout, limits: KeptChats) {
    let store = &mut pages.kept_chats;
    let Some(mut filling) = store.ahead.current.take() else { return };
    if let Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page))) = page {
        filling.page(*page, limits);
        if filling.next.is_some() {
            store.ahead.current = Some(filling);
        } else {
            filling.keep(store, limits, true);
        }
    } else if activity::read_end(client, &page).transient() {
        filling.keep(store, limits, false);
    } else {
        store.ahead.skip(filling.thread.task);
    }
}

pub(in crate::pages) fn owns(handle: Handle) -> bool {
    handle == HANDLE
}

#[derive(Clone, Copy)]
struct Candidate {
    task: u64,
    row: Row,
}

impl Store {
    #[expect(clippy::manual_find, reason = "the step subset does not use closures")]
    fn entry(&self, task: u64) -> Option<&super::Entry> {
        for entry in &self.windows {
            if entry.task == task {
                return Some(entry);
            }
        }
        None
    }

    fn candidate(&self, rows: &List<c::TaskLine>, me: &c::Me, project: u32, ahead: u32) -> Option<Candidate> {
        let mut refresh = None;
        let mut prior = None;
        for _ in 0..ahead.min(rows.len()) {
            let Some(row) = self.next_open(rows, project, prior) else { break };
            let task = row.chip.task;
            prior = Some((row.last_activity, task));
            if self.ahead.blocked.get(&task) == Some(&Blocked::Skipped) {
                continue;
            }
            let state = Some(RowState::of(row, me));
            let candidate = Candidate { task, row: Row { project: Some(row.project), state } };
            let Some(entry) = self.entry(task) else { return Some(candidate) };
            if refresh.is_none() && entry.row.state != state {
                refresh = Some(candidate);
            }
        }
        refresh
    }

    fn next_open<'a>(
        &self,
        rows: &'a List<c::TaskLine>,
        project: u32,
        prior: Option<(Wall, u64)>,
    ) -> Option<&'a c::TaskLine> {
        let mut found: Option<&c::TaskLine> = None;
        for row in rows {
            if row.project != project || !open(row) {
                continue;
            }
            if let Some(Blocked::Closed { .. }) = self.ahead.blocked.get(&row.chip.task) {
                continue;
            }
            let key = (row.last_activity, row.chip.task);
            if let Some(prior) = prior
                && !chats::newer(prior, key)
            {
                continue;
            }
            if let Some(best) = found
                && !chats::newer(key, (best.last_activity, best.chip.task))
            {
                continue;
            }
            found = Some(row);
        }
        found
    }
}

fn open(row: &c::TaskLine) -> bool {
    row.ended_at.is_none() && !chats::ended(&row.chip)
}

fn listed_open(rows: &List<c::TaskLine>, task: u64) -> bool {
    match line(rows, task) {
        Some(row) => open(row),
        None => false,
    }
}

/// Ask at most one background read, after the root has routed all foreground work.
pub fn read_ahead(root: &mut dyn Routing, env: &Env<Limits>) {
    let limits = env.limits.kept;
    if limits.ahead == 0
        || limits.ahead_bytes == 0
        || limits.ahead_pages == 0
        || limits.windows == 0
        || limits.bytes == 0
    {
        return;
    }
    let client = root.client();
    if client.link().state != Link::Live || client.reads_out() != 0 {
        return;
    }
    let Address::Home { project } = *root.pages().address() else { return };
    if !launchpad::answered(root, project) {
        return;
    }
    let parts = root.parts();
    let pages = parts.pages;
    let client = parts.client;
    let Some(chats) = &pages.chats else { return };
    let Some(rows) = chats.active_live(client) else { return };
    let Some(me) = pages.me(client) else { return };
    let store = &mut pages.kept_chats;
    if let Some(filling) = &store.ahead.current
        && filling.row.project != Some(project)
    {
        let filling = store.ahead.current.take().expect("the other launchpad held a window");
        filling.keep(store, limits, false);
    }
    // A held window that stops short of its newest end cannot catch up.
    // Skip it for this showing and give the other candidates their turn.
    for _ in 0..limits.ahead {
        if store.ahead.current.is_none() {
            let Some(candidate) = store.candidate(rows, me, project, limits.ahead) else { return };
            let filling = Filling::new(store, candidate, &env.limits, pages.chat_thinking);
            if filling.next.is_none() {
                filling.keep(store, limits, false);
                continue;
            }
            store.ahead.current = Some(Box::new(filling));
        }
        let Some(filling) = &mut store.ahead.current else { return };
        if let Some(read) = filling.next.take() {
            root.request(env, Request::Client(jig_client::Event::Read { handle: HANDLE, read: Readable::Jig(read) }));
        }
        return;
    }
}
