//! The standing list's lone-delegate reads (temper/docs/design/client/tui/pages/waiting.md, 3).
use super::{Pages, Request, Routing, chats, home};
use crate::{Address, ChatsFilter, Limits};
use core::cmp::Reverse;
use jig_client::{Client, Handle, Latest, Link, Told, Watchable, contract as c};
use skein_lib::{Env, List, Map, Queue, Wall};

// Home takes this many live-then-ended rows (temper/docs/design/client/pages/home.md, 1.1, Chats).
const HOME_CHAT_ROWS: usize = 5;

pub(super) fn went(pages: &mut Pages, address: &Address, returned: bool, out: &mut Queue<Request>) {
    // All and Live share their live rows. Closed is reconciled with no rows.
    if !returned && let (Address::Chats { .. }, Address::Chats { .. }) = (&pages.address, address) {
        return;
    }
    if returned || pages.address != *address {
        leave(pages, out);
    }
}

pub(super) fn leave(pages: &mut Pages, out: &mut Queue<Request>) {
    if let Some(reads) = pages.lone_delegates.take() {
        reads.leave(out);
    }
}

pub(super) fn configure_lists(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    signed_in: bool,
    chats_changed: bool,
    out: &mut Queue<Request>,
) {
    let project = if let Address::Home { project } = pages.address {
        if !pages.on_launchpad() {
            // Home also depends on the forge's To begin facts.
            return;
        }
        Some(project)
    } else if let Address::Chats { filter: ChatsFilter::All | ChatsFilter::Live } = pages.address {
        pages.project
    } else {
        None
    };
    if signed_in
        && let Some(project) = project
        && let Some(chats) = &pages.chats
        && let Some(rows) = chats.active_live(client)
    {
        if !chats_changed
            && let Some(reads) = &pages.lone_delegates
            && reads.project == project
        {
            return;
        }
        let reads = scoped(&mut pages.lone_delegates, project, env.limits.client.domain.reads, out);
        reads.reconcile(rows.as_slice(), Order::Activity, &mut pages.next, out);
    } else {
        leave(pages, out);
    }
}

pub(super) fn configure_home(root: &mut dyn Routing, env: &Env<Limits>) {
    let Address::Home { project } = *root.pages().address() else { return };
    if root.pages().on_launchpad() {
        return;
    }
    let client = root.client();
    let signed_in = match client.link().state {
        Link::Starting | Link::Live | Link::Offline => root.pages().me(client).is_some(),
        Link::SignedOut | Link::OutOfDate => false,
    };
    let showing = signed_in
        && home_rows(root.pages().chats.as_ref(), client, project).is_some()
        && !root.pages().has_goals(client, project)
        && !home::beginning(root, project, env.wall);
    let mut out = Queue::uncapped();
    let parts = root.parts();
    if showing && let Some(rows) = home_rows(parts.pages.chats.as_ref(), parts.client, project) {
        // Split the borrows of the published rows and their watches.
        let reads = scoped(&mut parts.pages.lone_delegates, project, env.limits.client.domain.reads, &mut out);
        reads.reconcile(rows, Order::Published, &mut parts.pages.next, &mut out);
    } else {
        leave(parts.pages, &mut out);
    }
    for _ in 0..out.len() {
        let request = out.pop().expect("one request per queued watch or release");
        root.request(env, request);
    }
}

fn home_rows<'a>(chats: Option<&'a chats::Chats>, client: &Client, project: u32) -> Option<&'a [c::TaskLine]> {
    let rows = chats?.active_live(client)?.as_slice();
    let rows = rows.get(..rows.len().min(HOME_CHAT_ROWS)).expect("the prefix is within the live rows");
    for row in rows {
        if eligible(row, project) {
            return Some(rows);
        }
    }
    None
}

fn eligible(row: &c::TaskLine, project: u32) -> bool {
    row.project == project
        && row.ended_at.is_none()
        && !chats::ended(&row.chip)
        && row.chip.details.details.live_delegates == 1
}

fn scoped<'a>(
    slot: &'a mut Option<LoneDelegates>,
    project: u32,
    bound: u32,
    out: &mut Queue<Request>,
) -> &'a mut LoneDelegates {
    if let Some(reads) = slot
        && reads.project != project
    {
        reads.leave(out);
        *slot = None;
    }
    slot.get_or_insert(LoneDelegates { project, watches: Map::with_capacity(bound) })
}

pub(super) fn told(pages: &Pages, told: &Told) -> bool {
    if let Some(reads) = &pages.lone_delegates {
        return reads.told(told);
    }
    false
}

/// The one list in front owns these watches, even when its Chats read is kept on leaving.
#[derive(Debug)]
pub(super) struct LoneDelegates {
    project: u32,
    watches: Map<u64, Handle>,
}

#[derive(Clone, Copy)]
enum Order {
    Published,
    Activity,
}

impl LoneDelegates {
    fn reconcile(&mut self, rows: &[c::TaskLine], order: Order, next: &mut u64, out: &mut Queue<Request>) {
        let bound = self.watches.capacity();
        let mut chosen = Map::with_capacity(bound);
        for (position, row) in rows.iter().enumerate() {
            if !eligible(row, self.project) {
                continue;
            }
            let key = match order {
                Order::Published => (Reverse(Wall::EPOCH), u64::try_from(position).expect("chat rows fit")),
                Order::Activity => (Reverse(row.last_activity), row.chip.task),
            };
            if chosen.len() == bound {
                let Some((&oldest, _)) = chosen.last() else { break };
                if key >= oldest {
                    continue;
                }
                chosen.remove(&oldest).expect("the oldest selected chat was present");
            }
            assert!(chosen.insert(key, row.chip.task).is_ok(), "a selected chat has room");
        }
        if self.same(&chosen) {
            return;
        }
        let mut kept = Map::with_capacity(bound);
        let mut opening = Queue::with_capacity(bound);
        for (_, &chat) in &chosen {
            let watch = match self.watches.remove(&chat) {
                Some(watch) => watch,
                None => {
                    let watch = super::handle(next);
                    opening.push(Request::Client(jig_client::Event::Watch {
                        handle: watch,
                        subject: delegate_subject(self.project, chat),
                    }));
                    watch
                }
            };
            assert!(kept.insert(chat, watch).is_ok(), "one watch per selected chat");
        }
        // Release the displaced watches before asking for their replacements.
        self.leave(out);
        self.watches = kept;
        for request in opening.into_boxed() {
            out.push(request);
        }
    }

    fn same(&self, chosen: &Map<(Reverse<Wall>, u64), u64>) -> bool {
        if chosen.len() != self.watches.len() {
            return false;
        }
        for (_, chat) in chosen {
            if self.watches.get(chat).is_none() {
                return false;
            }
        }
        true
    }

    fn leave(&self, out: &mut Queue<Request>) {
        for (_, &watch) in &self.watches {
            super::unwatch(watch, out);
        }
    }

    fn told(&self, told: &Told) -> bool {
        if let Told::Changed { handle } | Told::Ended { handle, .. } = told {
            for (_, watch) in &self.watches {
                if handle == watch {
                    return true;
                }
            }
        }
        false
    }
}

impl Pages {
    /// A visible chat row's one live direct delegate, once its read answers
    /// (temper/docs/design/client/tui/pages/waiting.md, 3, *The lone delegates' reads*).
    #[must_use]
    pub fn lone_delegate<'a>(&'a self, client: &'a Client, chat: u64) -> Option<&'a c::TaskLine> {
        let reads = self.lone_delegates.as_ref()?;
        let document = client.document(*reads.watches.get(&chat)?)?;
        if document.state == jig_client::State::Ended || document.too_large.is_some() {
            return None;
        }
        let Latest::Jig(c::Delivery::Tasks(tasks)) = document.latest? else { return None };
        tasks.rows.get(0)
    }
}

fn delegate_subject(project: u32, chat: u64) -> Watchable {
    Watchable::Jig(c::Subject::Tasks {
        // A Tasks watch delivers only the live group, across all live phases.
        query: c::TaskQuery {
            project: Some(project),
            requester: Some(c::Requester::Task(chat)),
            root: None,
            parent: None,
            label: None,
            phase: None,
            executor: None,
            tracked: None,
            work_roots: false,
            order: c::QueryOrder::Activity,
            parts: List::with_capacity(0),
        },
        window: 1,
    })
}
