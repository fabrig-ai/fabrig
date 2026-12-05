//! The TUI's launchpad reads (temper/docs/design/client/tui/pages/launchpad.md, 2 and 7).
use super::{Pages, Request, Root, Routing, all_home::ACROSS, chats, home, inbox, needs, needs::Need, team};
use crate::{Address, Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Key, Latest, Outcome, Told, Watchable, contract as c, shapes};
use skein_lib::{Env, List, Queue, Wall};

/// The launchpad's page reads while another page stands. The foreground owns
/// its own Home, inbox, composer and team slots.
#[derive(Debug)]
pub(super) struct Kept {
    project: u32,
    home: home::Home,
    left_off: LeftOff,
    inbox: Option<inbox::Inbox>,
    needs: Option<needs::Project>,
    chats: Option<chats::Chats>,
    team: team::Team,
}

impl Kept {
    pub(super) fn depart(pages: &mut Pages, address: &Address, out: &mut Queue<Request>) {
        if pages.kept_launchpad.is_some() && clears(address, pages.kept_project()) {
            Self::discard(pages, out);
        }
        let Address::Home { project } = pages.address else { return };
        let Some(left_off) = pages.left_off.take() else { return };
        let mut home = pages.home.take().expect("launchpad owns Home");
        if clears(address, Some(project)) {
            home.leave(out);
            left_off.leave(out);
            super::leave_project_needs(pages, out);
            pages.team.leave(out);
            return;
        }
        home.pause_looks();
        if let Some(chats) = &mut pages.chats {
            chats.leave_composer();
        }
        let mut team = team::Team::default();
        core::mem::swap(&mut pages.team, &mut team);
        pages.kept_launchpad = Some(Box::new(Self {
            project,
            home,
            left_off,
            inbox: pages.inbox.take(),
            needs: pages.needs.project.take(),
            chats: pages.chats.take(),
            team,
        }));
    }

    pub(super) fn enter(pages: &mut Pages, project: u32, out: &mut Queue<Request>) {
        if let Some(kept) = pages.kept_launchpad.take() {
            assert!(kept.project == project, "a different project's launchpad was left before entry");
            pages.home = Some(kept.home);
            pages.left_off = Some(kept.left_off);
            pages.inbox = kept.inbox;
            super::leave_project_needs(pages, out);
            pages.needs.project = kept.needs;
            if let Some(mut chats) = core::mem::replace(&mut pages.chats, kept.chats) {
                pages.next = pages.next.max(chats.leave(out));
            }
            pages.team.leave(out);
            pages.team = kept.team;
        } else {
            pages.home = Some(home::Home::new(project));
            if pages.launchpad {
                pages.left_off = Some(LeftOff::new(project, &mut pages.next));
                // The composer and /chats use these; To begin also counts Ask temper from them.
                pages.chats = Some(chats::Chats::new(pages.next));
                pages.next = pages.next.checked_add(3).expect("launchpad chat handles fit");
            }
        }
    }

    pub(super) fn discard(pages: &mut Pages, out: &mut Queue<Request>) {
        if let Some(mut kept) = pages.kept_launchpad.take() {
            kept.home.leave(out);
            kept.left_off.leave(out);
            if let Some(project) = kept.needs {
                project.leave(out);
            }
            if let Some(inbox) = kept.inbox {
                pages.next = pages.next.max(inbox.leave(out));
            }
            if let Some(mut chats) = kept.chats {
                pages.next = pages.next.max(chats.leave(out));
            }
            kept.team.leave(out);
        }
    }

    pub(super) fn configure(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
        let me = pages.me(client);
        let Some(kept) = &mut pages.kept_launchpad else { return };
        kept.left_off.configure(me, &env.limits, out);
        if me.is_some() {
            kept.home.watch_status(&mut pages.next, env.limits.forge, out);
            if kept.needs.is_none() {
                kept.needs = Some(needs::Project::open(kept.project, &env.limits, &mut pages.next, out));
            }
        }
        if let Some(project) = &kept.needs {
            configure_inbox(&mut kept.inbox, project, &mut pages.next, env, client, out);
        }
        if let Some(chats) = &mut kept.chats {
            chats.configure(me, Some(kept.project), &env.limits, out);
            chats.reconcile(client);
        }
        if client.link().state == jig_client::Link::Live
            && let Some(me) = me
        {
            kept.team.configure(
                &Address::Home { project: kept.project },
                true,
                me.party.number,
                env,
                client,
                &mut pages.next,
                out,
            );
        }
    }

    pub(super) fn told(
        pages: &mut Pages,
        env: &Env<Limits>,
        client: &Client,
        told: &Told,
        out: &mut Queue<Request>,
    ) -> bool {
        let Some(kept) = &mut pages.kept_launchpad else { return false };
        // Ways is a session watch. A kept Home reads its document without owning its tells.
        if let Told::Changed { handle } | Told::Ended { handle, .. } = told
            && *handle == forge::ways::handle()
        {
            return false;
        }
        if kept.left_off.told(told)
            || kept.home.told(told, client, env.limits.forge, env.now, out)
            || kept.team.told(env, client, told, out)
            || super::receive_project_needs(&mut kept.needs, &mut kept.inbox, &mut pages.next, client, told, out)
        {
            return true;
        }
        if let Some(chats) = &mut kept.chats
            && (chats.live_list.page(told, env, &mut pages.next, out)
                || chats.told(told.clone(), client, &Address::Home { project: kept.project }, out))
        {
            return true;
        }
        if let Some(inbox) = &mut kept.inbox {
            inbox.next = inbox.next.max(pages.next);
            let handled = inbox.told(client, env.now, told.clone(), &env.limits, out);
            pages.next = inbox.next;
            return handled;
        }
        false
    }

    pub(super) fn fire(
        &mut self,
        now: skein_lib::Time,
        link: jig_client::Link,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) {
        self.team.fire(now, out);
        if let Some(chats) = &mut self.chats {
            chats.live_list.fire(now, link, next, out);
        }
    }

    pub(super) fn next_deadline(&self) -> Option<skein_lib::Time> {
        let chats = match &self.chats {
            Some(chats) => chats.live_list.next_deadline(),
            None => None,
        };
        super::activity::earliest(self.team.next_deadline(), chats)
    }
}

pub(super) fn configure_inbox(
    inbox: &mut Option<inbox::Inbox>,
    project: &needs::Project,
    next: &mut u64,
    env: &Env<Limits>,
    client: &Client,
    out: &mut Queue<Request>,
) {
    if inbox.is_none() {
        let mut read = inbox::Inbox::for_launchpad(project, *next, &env.limits);
        if let Some(latest) = project.latest(client) {
            read.show_launchpad(project, latest, out);
        }
        *next = read.next;
        *inbox = Some(read);
    }
}

fn clears(address: &Address, kept: Option<u32>) -> bool {
    if let Address::Home { project } = address { kept != Some(*project) } else { start_address(address) }
}

pub(super) fn start_address(address: &Address) -> bool {
    *address == (Address::Inbox { filter: crate::address::Filter::ALL })
}

impl Pages {
    pub(super) fn kept_project(&self) -> Option<u32> {
        match &self.kept_launchpad {
            Some(kept) => Some(kept.project),
            None => None,
        }
    }

    pub(super) fn kept_inbox(&self) -> Option<&inbox::Inbox> {
        self.kept_launchpad.as_ref()?.inbox.as_ref()
    }
}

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
        && (home.status_answered() || home.status_too_large(client).is_some())
        && team::launchpad_answered(root, project)
        && (inbox.too_large(client).is_some() || pages.needs().launchpad_answered(inbox, approvals))
}

/// The selected project's open needs, once its inbox watch has delivered.
#[must_use]
pub fn needs(root: &dyn Root, project: u32) -> home::Needs {
    let pages = root.pages();
    if let Some(inbox) = pages.inbox()
        && inbox.filter.project == Some(project)
        && inbox.known()
        && inbox.too_large(root.client()).is_none()
    {
        return pages.needs().counted(inbox, root.forge().approvals());
    }
    home::Needs::Unknown
}

/// The last activity from the list's status watch: unknown until delivered, then a time or no activity.
#[must_use]
pub fn activity(root: &dyn Root, project: u32) -> Option<Option<Wall>> {
    for row in &root.pages().projects.statuses {
        if row.project == project {
            return row.activity;
        }
    }
    None
}

/// Change whether the TUI's project list stands, independently of navigation.
pub fn projects(pages: &mut Pages, env: &Env<Limits>, client: &Client, open: bool, out: &mut Queue<Request>) {
    pages.projects.open = open;
    configure_projects(pages, env, client, out);
}

/// Reconcile the list's reads when the launchpad, its picker, or `me` changes.
pub fn configure_projects(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
    if let Address::Home { project } = pages.address
        && pages.launchpad
        && pages.projects.open
        && pages.home.is_some()
        && let Some(me) = pages.me(client)
    {
        if let Some(inbox) = &pages.inbox {
            pages.next = pages.next.max(inbox.next);
        }
        pages.projects.configure(me, project, &mut pages.next, env.limits.forge, out);
        if let Some(inbox) = &mut pages.inbox {
            inbox.next = pages.next;
        }
    } else {
        pages.projects.leave(out);
    }
}

#[derive(Debug)]
pub(super) struct Projects {
    open: bool,
    statuses: List<ProjectStatus>,
}

#[derive(Debug)]
struct ProjectStatus {
    project: u32,
    handle: Option<Handle>,
    #[expect(clippy::option_option, reason = "a delivered status can hold no activity")]
    activity: Option<Option<Wall>>,
}

impl Projects {
    pub(super) fn new() -> Self {
        Self { open: false, statuses: List::with_capacity(ACROSS) }
    }

    fn configure(&mut self, me: &c::Me, current: u32, next: &mut u64, limits: forge::Limits, out: &mut Queue<Request>) {
        let mut statuses = List::with_capacity(ACROSS);
        let mut opening = Queue::with_capacity(ACROSS);
        for row in &me.projects {
            if row.project == current {
                continue;
            }
            if statuses.len() == ACROSS {
                break;
            }
            let status = match self.take(row.project) {
                Some(status) => status,
                None => {
                    let handle = if let Some(subject) = forge::status::watch(row.project, &limits) {
                        let handle = Handle { asker: Owner::Pages.asker(), number: *next };
                        *next = next.checked_add(1).expect("page handles fit");
                        opening.push(Request::Client(jig_client::Event::Watch { handle, subject }));
                        Some(handle)
                    } else {
                        None
                    };
                    ProjectStatus { project: row.project, handle, activity: None }
                }
            };
            statuses.push(status).expect("the first ACROSS other projects fit");
        }
        self.leave(out);
        self.statuses = statuses;
        for request in opening.into_boxed() {
            out.push(request);
        }
    }

    fn take(&mut self, project: u32) -> Option<ProjectStatus> {
        for (index, row) in self.statuses.iter().enumerate() {
            if row.project == project {
                return self.statuses.swap_remove(u32::try_from(index).expect("project index fits"));
            }
        }
        None
    }

    pub(super) fn leave(&mut self, out: &mut Queue<Request>) {
        for row in &self.statuses {
            if let Some(handle) = row.handle {
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
            }
        }
        self.statuses.clear();
    }

    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        limits: forge::Limits,
        out: &mut Queue<Request>,
    ) -> bool {
        let (handle, ended) = match told {
            Told::Changed { handle } => (*handle, false),
            Told::Ended { handle, .. } => (*handle, true),
            Told::Link { .. }
            | Told::Pending { .. }
            | Told::Answered { .. }
            | Told::Kept { .. }
            | Told::Dropped { .. }
            | Told::Text { .. }
            | Told::Page { .. } => return false,
        };
        for row in self.statuses.iter_mut() {
            if row.handle != Some(handle) {
                continue;
            }
            row.activity = if ended {
                row.handle = None;
                out.push(Request::Client(jig_client::Event::Unwatch { handle }));
                None
            } else {
                status_activity(client, handle, row.project, limits)
            };
            return true;
        }
        false
    }
}

#[expect(clippy::option_option, reason = "a delivered status can hold no activity")]
fn status_activity(client: &Client, handle: Handle, project: u32, limits: forge::Limits) -> Option<Option<Wall>> {
    let document = client.document(handle)?;
    if document.state == jig_client::State::Ended {
        return None;
    }
    let Latest::Family(record) = document.latest? else { return None };
    let status = forge::status::document(record, limits)?;
    if status.project != project {
        return None;
    }
    Some(match status.last_landed.max(status.last_main) {
        Some(at) => Some(Wall::from_nanos(at)),
        None => None,
    })
}

/// Keep the asking tasks for the displayed needs, without adding reads to browser Home.
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let pages = root.pages();
    let inbox = if pages.left_off.is_some() { pages.inbox() } else { pages.kept_inbox() };
    let Some(inbox) = inbox else { return };
    if !inbox.known() {
        return;
    }
    let cards = pages.needs().launchpad_needs(inbox, root.forge().approvals()).map(card_handle);
    let mut requests = Queue::uncapped();
    let pages = root.pages_mut();
    let inbox = if let Some(kept) = &mut pages.kept_launchpad { &mut kept.inbox } else { &mut pages.inbox };
    let inbox = inbox.as_mut().expect("launchpad inbox");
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
    /// These two watches contribute independent rows to Left off.
    #[must_use]
    pub fn too_large(&self, client: &Client) -> [Option<jig_client::TooLarge>; 2] {
        [task_refusal(client, self.chats), task_refusal(client, self.goals)]
    }
    fn answered(&self, client: &Client) -> bool {
        let [chats, goals] = self.too_large(client);
        (self.chat_query.is_none() || self.chats(client).is_some() || chats.is_some())
            && (self.goal_query.is_none() || self.goals(client).is_some() || goals.is_some())
    }
    pub(super) fn configure(&mut self, me: Option<&c::Me>, limits: &Limits, out: &mut Queue<Request>) {
        let Some(me) = me else { return };
        for (template, tracked, handle, held) in [
            (shapes::CHAT, None, self.chats, &mut self.chat_query),
            (shapes::GOAL, Some(true), self.goals, &mut self.goal_query),
        ] {
            let query = match shapes::template(me, self.project, template) {
                Some(template) => Some(c::TaskQuery {
                    parts: List::with_capacity(0),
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
fn task_refusal(client: &Client, handle: Handle) -> Option<jig_client::TooLarge> {
    client.document(handle)?.too_large
}
fn tasks(client: &Client, handle: Handle) -> Option<&c::Tasks> {
    let document = client.document(handle)?;
    if document.state == jig_client::State::Ended || document.too_large.is_some() {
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

    /// The launchpad's open chat, from the same live read as its row.
    #[must_use]
    #[expect(clippy::manual_find, reason = "the page reads a line without an iterator closure")]
    pub fn live_chat<'a>(&'a self, client: &'a Client, task: u64) -> Option<&'a c::TaskLine> {
        let me = self.me(client)?;
        for row in self.chats()?.live(client)? {
            if row.chip.task == task
                && row.ended_at.is_none()
                && !chats::ended(&row.chip)
                && super::contains(me, Some(row.project))
            {
                return Some(row);
            }
        }
        None
    }

    #[must_use]
    pub fn closable_chat<'a>(&'a self, client: &'a Client, task: u64) -> Option<&'a c::TaskLine> {
        if let Some(RowClose::Sent { .. }) = &self.row_close {
            return None;
        }
        let row = self.live_chat(client, task)?;
        if row.chip.details.details.live_delegates != 0 {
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
