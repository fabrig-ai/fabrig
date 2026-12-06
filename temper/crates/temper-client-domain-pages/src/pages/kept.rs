//! The root's committed chat windows (temper/docs/design/client/tui/pages/kept-chats.md, 1 and 2).
use super::{Pages, chats::Chats};
use crate::limits::KeptChats;
use jig_client::{Client, Link, contract as c, facts, thread::Kept};

mod ahead;
pub use ahead::read_ahead;
pub(super) use ahead::{answered, owns};
use skein_lib::{List, Queue};

#[derive(Debug)]
pub(super) struct Store {
    // Least recently used at the head. Taking a window preserves the rest's order.
    windows: Queue<Entry>,
    bytes: u64,
    ahead: ahead::Ahead,
}

#[derive(Debug)]
struct Entry {
    task: u64,
    window: Kept,
    weight: u64,
    row: Row,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    // Home's list is project-scoped; it cannot retire another project's windows.
    project: Option<u32>,
    state: Option<RowState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowState {
    Working,
    RunWaiting,
    HostRefused,
    WaitingForYou,
    WaitingFor,
    Parked,
    Retrying,
    Held,
    Closing,
    Ended,
}

impl RowState {
    pub(super) fn of(line: &c::TaskLine, me: &c::Me) -> Self {
        use facts::ChatStatus as Status;
        match facts::chat_status(&line.chip, &line.waits_on, None, line.project, me) {
            Status::Starting | Status::Writing | Status::Tool { .. } | Status::Working { .. } => Self::Working,
            Status::RunWaiting(_) => Self::RunWaiting,
            Status::HostRefused(_) => Self::HostRefused,
            Status::WaitingForYou { .. } => Self::WaitingForYou,
            Status::WaitingFor(_) => Self::WaitingFor,
            Status::Parked => Self::Parked,
            Status::Retrying { .. } => Self::Retrying,
            Status::Held(_) => Self::Held,
            Status::Closing => Self::Closing,
            Status::Ended { .. } => Self::Ended,
        }
    }
}

impl Store {
    pub(super) fn new() -> Self {
        Self { windows: Queue::with_capacity(0), bytes: 0, ahead: ahead::Ahead::new() }
    }

    pub(super) fn clear(&mut self) {
        self.windows.clear();
        self.bytes = 0;
        self.ahead = ahead::Ahead::new();
    }

    pub(super) fn shown(&mut self) {
        self.ahead.shown();
    }

    pub(super) fn closed(&mut self, task: u64, project: u32) {
        self.ahead.close(task, project);
        drop(self.take(task));
    }

    pub(super) fn open(&mut self, task: u64) -> Option<Kept> {
        if let Some(window) = self.ahead.take(task) {
            return Some(window);
        }
        let (window, _) = self.take(task)?;
        Some(window)
    }

    pub(super) fn insert(&mut self, task: u64, window: Kept, row: Row, limits: KeptChats) {
        let weight = window.weight();
        if limits.windows == 0 || weight == 0 || weight > limits.bytes {
            return;
        }
        drop(self.take(task));
        if self.windows.capacity() < limits.windows {
            self.windows.raise(limits.windows);
        }
        let room = limits.bytes.checked_sub(weight).expect("the new window fits alone");
        for _ in 0..self.windows.len() {
            if self.windows.len() < limits.windows && self.bytes <= room {
                break;
            }
            let oldest = self.windows.pop().expect("eviction has a kept window");
            self.debit(oldest.weight);
        }
        self.bytes = self.bytes.checked_add(weight).expect("eviction made room for the new window");
        self.windows.push(Entry { task, window, weight, row });
    }

    pub(super) fn take(&mut self, task: u64) -> Option<(Kept, Option<RowState>)> {
        let mut found = None;
        for _ in 0..self.windows.len() {
            let entry = self.windows.pop().expect("rotation has a kept window");
            if entry.task == task {
                self.debit(entry.weight);
                found = Some((entry.window, entry.row.state));
            } else {
                self.windows.push(entry);
            }
        }
        found
    }

    fn debit(&mut self, weight: u64) {
        self.bytes = self.bytes.checked_sub(weight).expect("the store counted the removed window");
    }

    fn retain_listed(&mut self, project: u32, rows: &List<c::TaskLine>) {
        self.ahead.retain_listed(project, rows);
        for _ in 0..self.windows.len() {
            let mut entry = self.windows.pop().expect("rotation has a kept window");
            if entry.row.project.is_some() && entry.row.project != Some(project) {
                self.windows.push(entry);
            } else if line(rows, entry.task).is_some() {
                entry.row.project = Some(project);
                self.windows.push(entry);
            } else {
                self.debit(entry.weight);
            }
        }
    }
}

pub(super) fn published(store: &mut Store, chats: &mut Chats, project: u32, client: &Client) {
    if chats.live_list.take_publication()
        && let Some(rows) = chats.active_live(client)
    {
        store.retain_listed(project, rows);
    }
}

pub(super) fn leaving(pages: &Pages, client: &Client, limits: KeptChats) -> Option<Row> {
    if limits.windows == 0 || limits.bytes == 0 || limits.leaving == 0 {
        return None;
    }
    if let Link::SignedOut | Link::OutOfDate = client.link().state {
        return None;
    }
    let chat = pages.chat.as_ref()?;
    if !chat.keep_on_leave() {
        return None;
    }
    let project = match chat.task(client) {
        Some(task) => Some(task.project),
        None => None,
    };
    let Some(found) = home_line(pages, client, chat.task) else { return Some(Row { project, state: None }) };
    let state = match pages.me(client) {
        Some(me) => Some(RowState::of(found, me)),
        None => None,
    };
    Some(Row { project: Some(found.project), state })
}

fn home_line<'a>(pages: &'a Pages, client: &Client, task: u64) -> Option<&'a c::TaskLine> {
    let chats = super::launchpad::home_chats(pages)?;
    line(chats.live(client)?, task)
}

#[expect(clippy::manual_find, reason = "the step subset does not use closures")]
fn line(rows: &List<c::TaskLine>, task: u64) -> Option<&c::TaskLine> {
    for row in rows {
        if row.chip.task == task {
            return Some(row);
        }
    }
    None
}
