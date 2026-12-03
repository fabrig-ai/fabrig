//! The TUI's launchpad reads (temper/docs/design/client/tui/pages/launchpad.md, 2 and 7).
use super::{Pages, Request, Root, Routing, needs::Need, team};
use crate::{Address, Limits, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Key, Latest, Outcome, Told, Watchable, contract as c, shapes};
use skein_lib::{Env, Queue};

/// Whether the open launchpad Home has whole answers for its start's reads.
#[must_use]
pub fn answered(root: &dyn Root, project: u32) -> bool {
    let pages = root.pages();
    if pages.address() != &(Address::Home { project }) {
        return false;
    }
    let (Some(left_off), Some(inbox), Some(home)) = (pages.left_off(), pages.inbox(), pages.home()) else {
        return false;
    };
    let client = root.client();
    let approvals = root.forge().approvals();
    inbox.filter.project == Some(project)
        && inbox.needs_answered(client)
        && approvals.known()
        && left_off.answered(client)
        && home.status_answered()
        && team::launchpad_answered(root, project)
        && root.forge().ways(project).is_some()
        && pages.needs().launchpad_answered(inbox, approvals)
}

/// Keep the asking tasks for the displayed needs, without adding reads to browser Home.
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let pages = root.pages();
    let (Some(_), Some(inbox)) = (pages.left_off(), pages.inbox()) else { return };
    if !inbox.known() {
        return;
    }
    let cards = pages.needs().launchpad_needs(inbox, root.forge().approvals()).map(card_handle);
    let mut requests = Queue::uncapped();
    let pages = root.pages_mut();
    let inbox = pages.inbox.as_mut().expect("launchpad inbox");
    inbox.next = inbox.next.max(pages.next);
    inbox.launchpad_tasks(&cards, &mut requests);
    pages.next = inbox.next;
    while let Some(request) = requests.pop() {
        root.request(env, request);
    }
}

fn card_handle(need: Option<Need<'_>>) -> Option<Handle> {
    match need {
        Some(Need::Card(card)) => Some(card.handle),
        Some(Need::Approval(_) | Need::Follow { .. }) | None => None,
    }
}

#[derive(Debug)]
pub struct LeftOff {
    project: u32,
    chats: Handle,
    goals: Handle,
    chat_query: Option<c::TaskQuery>,
    goal_query: Option<c::TaskQuery>,
}
impl LeftOff {
    pub(super) fn new(project: u32, next: &mut u64) -> Self {
        let chats = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("page handles fit");
        let goals = Handle { asker: Owner::Pages.asker(), number: *next };
        *next = next.checked_add(1).expect("page handles fit");
        Self { project, chats, goals, chat_query: None, goal_query: None }
    }
    #[must_use]
    pub fn chats<'a>(&self, client: &'a Client) -> Option<&'a c::Tasks> {
        tasks(client, self.chats)
    }
    #[must_use]
    #[expect(clippy::manual_find, reason = "the page reads a line without an iterator closure")]
    pub fn chat<'a>(&self, client: &'a Client, task: u64) -> Option<&'a c::TaskLine> {
        for row in &self.chats(client)?.rows {
            if row.chip.task == task {
                return Some(row);
            }
        }
        None
    }
    #[must_use]
    pub fn goals<'a>(&self, client: &'a Client) -> Option<&'a c::Tasks> {
        tasks(client, self.goals)
    }
    fn answered(&self, client: &Client) -> bool {
        (self.chat_query.is_none() || self.chats(client).is_some())
            && (self.goal_query.is_none() || self.goals(client).is_some())
    }
    pub(super) fn configure(&mut self, me: Option<&c::Me>, limits: &Limits, out: &mut Queue<Request>) {
        let Some(me) = me else { return };
        for (template, tracked, handle, held) in [
            (shapes::CHAT, None, self.chats, &mut self.chat_query),
            (shapes::GOAL, Some(true), self.goals, &mut self.goal_query),
        ] {
            let query = match shapes::template(me, self.project, template) {
                Some(template) => Some(c::TaskQuery {
                    parts: skein_lib::List::with_capacity(0),
                    project: Some(self.project),
                    requester: Some(c::Requester::Person(me.party.number)),
                    root: None,
                    parent: None,
                    label: Some(template.label),
                    phase: None,
                    executor: None,
                    tracked,
                    order: c::QueryOrder::Activity,
                }),
                None => None,
            };
            if *held == query {
                continue;
            }
            if held.is_some() {
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            }
            held.clone_from(&query);
            if let Some(query) = query {
                out.push(Request::Client(jig_client::Event::Watch {
                    handle,
                    subject: Watchable::Jig(c::Subject::Tasks { query, window: limits.client.domain.rows }),
                }));
            }
        }
    }
    pub(super) fn told(&self, told: &Told) -> bool {
        match told {
            Told::Changed { handle } | Told::Ended { handle, .. } => *handle == self.chats || *handle == self.goals,
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Page { .. } => false,
        }
    }
    pub(super) fn leave(&self, out: &mut Queue<Request>) {
        for (handle, query) in [(self.chats, self.chat_query.clone()), (self.goals, self.goal_query.clone())] {
            if query.is_some() {
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            }
        }
    }
}
fn tasks(client: &Client, handle: Handle) -> Option<&c::Tasks> {
    let document = client.document(handle)?;
    if document.state == jig_client::State::Ended {
        return None;
    }
    match document.latest {
        Some(Latest::Jig(c::Delivery::Tasks(tasks))) => Some(tasks),
        Some(Latest::Jig(_) | Latest::Family(_)) | None => None,
    }
}

/// The launchpad's close uses the page's common confirmation but has no open Chat.
#[derive(Debug)]
pub(super) enum RowClose {
    Prepared { project: u32, ask: Box<c::Ask> },
    Sent { key: Key },
    Answered { outcome: Outcome },
}

impl Pages {
    #[must_use]
    pub const fn row_close_prepared(&self) -> bool {
        match self.row_close {
            Some(RowClose::Prepared { .. }) => true,
            Some(RowClose::Sent { .. } | RowClose::Answered { .. }) | None => false,
        }
    }

    #[must_use]
    pub const fn row_close_outcome(&self) -> Option<&Outcome> {
        match &self.row_close {
            Some(RowClose::Answered { outcome }) => Some(outcome),
            Some(RowClose::Prepared { .. } | RowClose::Sent { .. }) | None => None,
        }
    }

    #[must_use]
    pub fn closable_chat<'a>(&self, client: &'a Client, task: u64) -> Option<&'a c::TaskLine> {
        if let Some(RowClose::Sent { .. }) = &self.row_close {
            return None;
        }
        let row = self.left_off()?.chat(client, task)?;
        let me = self.me(client)?;
        if row.ended_at.is_some()
            || super::chats::ended(&row.chip)
            || row.chip.details.details.live_delegates != 0
            || !super::contains(me, Some(row.project))
        {
            return None;
        }
        Some(row)
    }
}

pub(super) fn prepare_close(pages: &mut Pages, client: &Client, project: u32, task: u64) {
    let Some(row) = pages.closable_chat(client, task) else { return };
    if row.project != project {
        return;
    }
    let Some(me) = pages.me(client) else { return };
    let reason = c::Text::new(Box::from(*b"Chat closed"), u32::MAX).expect("bounded close reason");
    let Ok(ask) = shapes::close_chat(me, project, task, &[], reason) else { return };
    pages.row_close = Some(RowClose::Prepared { project, ask: Box::new(ask) });
    pages.deleting = None;
    pages.confirm = Some(crate::acts::Confirm {
        object: c::ObjectKey::Task(task),
        revision: None,
        act: c::ActKind::Cancel,
        again: None,
        sent: None,
        failed: None,
    });
}

pub(super) fn send_close(pages: &mut Pages, client: &Client, out: &mut Queue<Request>) {
    let Some(RowClose::Prepared { project, ask }) = pages.row_close.take() else { return };
    let Some(mut open) = pages.confirm.take() else { return };
    let c::ObjectKey::Task(task) = open.object else { return };
    // The row may have gained work since the question was drawn.
    let Some(row) = pages.closable_chat(client, task) else { return };
    if row.project != project {
        return;
    }
    pages.serial = pages.serial.checked_add(1).expect("row close keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: pages.serial };
    pages.row_close = Some(RowClose::Sent { key });
    open.sent = Some(key);
    pages.confirm = Some(open);
    out.push(Request::Client(jig_client::Event::Send { key, name: None, request: jig_client::Ask::Jig(ask) }));
}

pub(super) fn close_answer(pages: &mut Pages, told: &Told) -> bool {
    if let Told::Answered { key, outcome } = told
        && let Some(RowClose::Sent { key: sent }) = &pages.row_close
        && key == sent
    {
        if let Some(open) = &pages.confirm
            && open.sent == Some(*key)
        {
            pages.confirm = None;
        }
        pages.row_close = Some(RowClose::Answered { outcome: outcome.clone() });
        return true;
    }
    false
}
