//! The TUI's launchpad reads (temper/docs/design/client/tui/pages/launchpad.md, 2 and 7).
use super::{
    Pages, Request, Root, Routing, all_home::ACROSS, changes, chats, home, inbox, kept, needs, needs::Need,
    project_ways, team, work,
};
use crate::{Address, Limits, forge, owner::Owner};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_client::{Client, Handle, Key, Latest, Link, Outcome, Told, Watchable, contract as c, shapes};
use skein_lib::{Env, List, Map, Queue, Time, Wall};

/// The launchpad's page reads while another page stands. The foreground owns
/// its own Home, inbox, composer and team slots.
#[derive(Debug)]
pub(super) struct Kept {
    project: u32,
    home: home::Home,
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
        if !pages.on_launchpad() {
            return;
        }
        let mut home = pages.home.take().expect("launchpad owns Home");
        if clears(address, Some(project)) {
            home.leave(out);
            super::leave_project_needs(pages, out);
            pages.team.leave(out);
            return;
        }
        // Unlike the Chats list, these supplementary watches are only for Home's rows.
        home.leave_lone_delegates(out);
        home.hide_status_tab();
        if let Some(chats) = &mut pages.chats {
            chats.leave_composer();
        }
        let mut team = team::Team::default();
        core::mem::swap(&mut pages.team, &mut team);
        pages.kept_launchpad = Some(Box::new(Self {
            project,
            home,
            inbox: pages.inbox.take(),
            needs: pages.needs.project.take(),
            chats: pages.chats.take(),
            team,
        }));
    }

    pub(super) fn enter(pages: &mut Pages, project: u32, out: &mut Queue<Request>) {
        pages.kept_chats.shown();
        if let Some(kept) = pages.kept_launchpad.take() {
            assert!(kept.project == project, "a different project's launchpad was left before entry");
            pages.home = Some(kept.home);
            pages.inbox = kept.inbox;
            super::leave_project_needs(pages, out);
            pages.needs.project = kept.needs;
            if let Some(mut chats) = core::mem::replace(&mut pages.chats, kept.chats) {
                pages.next = pages.next.max(chats.leave(out));
            }
            pages.team.leave(out);
            pages.team = kept.team;
        } else {
            pages.home = Some(home::Home::new(project, pages.launchpad));
            if pages.launchpad {
                // The composer and /chats use these; To begin also counts Ask temper from them.
                pages.chats = Some(chats::Chats::new(pages.next));
                pages.next = pages.next.checked_add(3).expect("launchpad chat handles fit");
            }
        }
    }

    pub(super) fn discard(pages: &mut Pages, out: &mut Queue<Request>) {
        if let Some(mut kept) = pages.kept_launchpad.take() {
            kept.home.leave(out);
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

    pub(super) fn reset_status_reader(pages: &mut Pages, out: &mut Queue<Request>) {
        if let Some(kept) = &mut pages.kept_launchpad {
            kept.home.reset_status_reader(false, out);
        }
    }

    pub(super) fn configure(pages: &mut Pages, env: &Env<Limits>, client: &Client, out: &mut Queue<Request>) {
        let me = pages.me(client);
        let Some(kept) = &mut pages.kept_launchpad else { return };
        if me.is_some() {
            kept.home.configure(client, &mut pages.next, &env.limits, out);
            if kept.needs.is_none() {
                kept.needs = Some(needs::Project::open(kept.project, &env.limits, &mut pages.next, out));
            }
        }
        if let Some(project) = &kept.needs {
            configure_inbox(&mut kept.inbox, project, &mut pages.next, env, client, out);
        }
        if let Some(chats) = &mut kept.chats {
            chats.configure(me, Some(kept.project), &env.limits, out);
            kept::published(&mut pages.kept_chats, chats, kept.project, client);
            chats.reconcile(client);
        }
        if client.link().state == Link::Live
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
        if let Some(tab) = &mut kept.home.status_tab
            && tab.told(told, client, env, &mut pages.next, out)
        {
            return true;
        }
        if kept.home.told(told, client, env.limits.forge, env.now, out)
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

    pub(super) fn fire_status_tab(&mut self, now: Time, link: Link, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(tab) = &mut self.home.status_tab {
            tab.fire(now, link, next, out);
        }
    }

    pub(super) fn fire(&mut self, now: Time, link: Link, next: &mut u64, out: &mut Queue<Request>) {
        self.team.fire(now, out);
        if let Some(chats) = &mut self.chats {
            chats.live_list.fire(now, link, next, out);
        }
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        let status_tab = match &self.home.status_tab {
            Some(tab) => tab.next_deadline(),
            None => None,
        };
        let chats = match &self.chats {
            Some(chats) => chats.live_list.next_deadline(),
            None => None,
        };
        super::activity::earliest(self.team.next_deadline(), super::activity::earliest(status_tab, chats))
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

pub(super) fn home_chats(pages: &Pages) -> Option<&chats::Chats> {
    if let Address::Home { .. } = pages.address {
        return pages.chats.as_ref();
    }
    pages.kept_launchpad.as_ref()?.chats.as_ref()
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

pub(super) fn configure_lone_delegates(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    signed_in: bool,
    chats_changed: bool,
    out: &mut Queue<Request>,
) {
    let Some(home) = &mut pages.home else { return };
    if signed_in
        && home.launchpad
        && let Address::Home { project } = pages.address
        && let Some(chats) = &pages.chats
        && let Some(rows) = chats.active_live(client)
    {
        if chats_changed || home.lone_delegates.is_none() {
            let reads = home.lone_delegates.get_or_insert(LoneDelegates::new(env.limits.client.domain.reads));
            reads.reconcile(project, rows.as_slice(), &mut pages.next, out);
        }
    } else {
        home.leave_lone_delegates(out);
    }
}

pub(super) fn lone_delegate_told(pages: &Pages, told: &Told) -> bool {
    if let Some(home) = &pages.home
        && let Some(reads) = &home.lone_delegates
    {
        return reads.told(told);
    }
    false
}

/// The foreground launchpad's lone-delegate watches (temper/docs/design/client/tui/pages/waiting.md, 3).
#[derive(Debug)]
pub(super) struct LoneDelegates {
    watches: Map<u64, Handle>,
}

impl LoneDelegates {
    const fn new(bound: u32) -> Self {
        Self { watches: Map::with_capacity(bound) }
    }

    fn reconcile(&mut self, project: u32, rows: &[c::TaskLine], next: &mut u64, out: &mut Queue<Request>) {
        let bound = self.watches.capacity();
        let mut chosen = Map::with_capacity(bound);
        for row in rows {
            if row.project != project
                || row.ended_at.is_some()
                || chats::ended(&row.chip)
                || row.chip.details.details.live_delegates != 1
            {
                continue;
            }
            let key = (Reverse(row.last_activity), row.chip.task);
            if chosen.len() == bound {
                let Some((&oldest, ())) = chosen.last() else { break };
                if key >= oldest {
                    continue;
                }
                chosen.remove(&oldest).expect("the oldest selected chat was present");
            }
            assert!(chosen.insert(key, ()).is_ok(), "a selected chat has room");
        }
        let mut kept = Map::with_capacity(bound);
        let mut opening = Queue::with_capacity(bound);
        for (&(_, chat), ()) in &chosen {
            let watch = match self.watches.remove(&chat) {
                Some(watch) => watch,
                None => {
                    let watch = super::handle(next);
                    opening.push(Request::Client(jig_client::Event::Watch {
                        handle: watch,
                        subject: delegate_subject(project, chat),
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

    pub(super) fn leave(&self, out: &mut Queue<Request>) {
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

/// A tab's part of the launchpad's start reads (temper/docs/design/client/tui/pages/loading.md, 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Chats,
    Needs,
    Team,
}

/// The tab's reads have a value, are still out, or ended for good without a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadState {
    Out,
    Answered,
    Failed,
}

/// The foreground tab's read state, independent of the run's start wait.
#[must_use]
pub fn read_state(root: &dyn Root, project: u32, part: Part) -> ReadState {
    let pages = root.pages();
    if !showing(pages, project) {
        return ReadState::Out;
    }
    let client = root.client();
    match part {
        Part::Chats => match pages.chats() {
            Some(chats) => chats.first_window(client),
            None => ReadState::Out,
        },
        Part::Needs => {
            let Some(inbox) = pages.inbox() else { return ReadState::Out };
            if inbox.filter.project != Some(project) {
                return ReadState::Out;
            }
            let session = pages.needs();
            let approvals = root.forge().approvals();
            let ended = if let Some(read) = &session.project { read.ended } else { false };
            if ended
                || inbox.too_large(client).is_some()
                || approvals.failed(client)
                || session.launchpad_failed(inbox, approvals)
            {
                ReadState::Failed
            } else if needs_answered(root, project) {
                ReadState::Answered
            } else {
                ReadState::Out
            }
        }
        Part::Team => team::launchpad_read(root, project),
    }
}

/// One-shot reads whose reply says to keep the wait, rather than a failure line.
pub(super) const fn interrupted(page: &jig_client::Readout) -> bool {
    let jig_client::Readout::Jig(c::ReadResult::None(why)) = page else { return false };
    match why {
        c::ReadNone::Unreachable | c::ReadNone::Busy | c::ReadNone::SignedOut => true,
        c::ReadNone::TooLarge { .. }
        | c::ReadNone::TooLinked { .. }
        | c::ReadNone::Malformed
        | c::ReadNone::Unknown
        | c::ReadNone::Refused
        | c::ReadNone::Gone => false,
    }
}

fn showing(pages: &Pages, project: u32) -> bool {
    pages.on_launchpad() && pages.address() == &(Address::Home { project })
}

fn needs_answered(root: &dyn Root, project: u32) -> bool {
    let pages = root.pages();
    let Some(inbox) = pages.inbox() else { return false };
    let client = root.client();
    let approvals = root.forge().approvals();
    inbox.filter.project == Some(project)
        && inbox.needs_answered(client)
        && approvals.known()
        && (inbox.too_large(client).is_some() || pages.needs().launchpad_answered(inbox, approvals))
}

/// Whether the open launchpad Home has whole answers for its start's reads.
#[must_use]
pub fn answered(root: &dyn Root, project: u32) -> bool {
    showing(root.pages(), project)
        && read_state(root, project, Part::Chats) == ReadState::Answered
        && root.forge().settings_newest().is_some()
        && team::launchpad_answered(root, project)
        && needs_answered(root, project)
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
    let inbox = if pages.on_launchpad() { pages.inbox() } else { pages.kept_inbox() };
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

/// The reads kept from the launchpad's first showing of its Status tab.
#[derive(Debug)]
pub struct StatusTab {
    pub(super) shown: bool,
    work: Option<Box<WorkReads>>,
}

#[derive(Debug)]
struct WorkReads {
    roots: work::roots::Roots,
    ways: project_ways::ProjectWays,
    changes: changes::Changes,
}

impl StatusTab {
    pub(super) const fn new() -> Self {
        Self { shown: true, work: None }
    }

    /// The live line of a piece on the Status tab's complete root list.
    #[must_use]
    pub fn line(&self, client: &Client, task: u64) -> Option<&c::TaskLine> {
        let roots = &self.work.as_ref()?.roots;
        for row in roots.lines(client) {
            if row.chip.task == task {
                return roots.is_root(row).then_some(row);
            }
        }
        None
    }

    #[must_use]
    pub fn too_large(&self, client: &Client) -> Option<jig_client::TooLarge> {
        let reads = self.work.as_ref()?;
        reads.roots.too_large(client).or(reads.ways.too_large(client)).or(reads.changes.too_large(client))
    }

    pub(super) fn configure(
        &mut self,
        project: u32,
        client: &Client,
        next: &mut u64,
        limits: &Limits,
        out: &mut Queue<Request>,
    ) {
        if self.work.is_none() {
            let mut roots = work::roots::Roots::open(project, limits, next, out);
            roots.open_history(client, next, out);
            let ways = project_ways::ProjectWays::new(project, next, limits.forge, out);
            let mut changes = changes::Changes::new(project);
            changes.configure(next, limits.forge, out);
            self.work = Some(Box::new(WorkReads { roots, ways, changes }));
        }
    }

    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        env: &Env<Limits>,
        next: &mut u64,
        out: &mut Queue<Request>,
    ) -> bool {
        let Some(reads) = &mut self.work else { return false };
        if reads.roots.told(client, told, out) || reads.roots.list.page(told, env, next, out) {
            reads.roots.retain_parts();
            return true;
        }
        reads.ways.told(told, client, env.limits.forge, out) || reads.changes.told(told, client, env.limits.forge, out)
    }

    pub(super) fn fire(&mut self, now: Time, link: Link, next: &mut u64, out: &mut Queue<Request>) {
        if let Some(reads) = &mut self.work {
            reads.roots.list.fire(now, link, next, out);
        }
    }

    pub(super) fn next_deadline(&self) -> Option<Time> {
        self.work.as_ref()?.roots.list.next_deadline()
    }

    pub(super) fn leave(self, out: &mut Queue<Request>) {
        if let Some(mut reads) = self.work {
            reads.roots.leave(out);
            reads.ways.leave(out);
            reads.changes.leave(out);
        }
    }
}

/// The person's pieces in flight on the project's launchpad, in Work's order.
#[must_use]
pub fn work(root: &dyn Root, project: u32) -> Option<List<work::Piece>> {
    let pages = root.pages();
    if pages.project() != Some(project) {
        return None;
    }
    let person = pages.me(root.client())?.party.number;
    let reads = pages.launchpad_status_tab()?.work.as_ref()?;
    let flight = work::roots::project_flight(root, project, &reads.roots, &reads.ways, &reads.changes, Some(person))?;
    Some(flight.pieces)
}

/// The project's ended pieces on the launchpad, in Work's order.
#[must_use]
pub fn history(root: &dyn Root, project: u32) -> Option<work::History> {
    let pages = root.pages();
    if pages.address() != &(Address::Home { project }) || pages.project() != Some(project) {
        return None;
    }
    let reads = pages.launchpad_status_tab()?.work.as_ref()?;
    reads.roots.history(root.client(), &reads.ways)
}

pub(super) fn more_ended(pages: &mut Pages, project: u32, out: &mut Queue<Request>) {
    if let Some(home) = &mut pages.home
        && let Some(tab) = &mut home.status_tab
        && tab.shown
        && let Some(reads) = &mut tab.work
    {
        reads.roots.more_ended(project, out);
    }
}

/// Open the Status tab's reads once and change whether the tab is visible.
pub fn status_tab(pages: &mut Pages, env: &Env<Limits>, client: &Client, shown: bool, out: &mut Queue<Request>) {
    let me = pages.me(client);
    let Some(home) = &mut pages.home else { return };
    if !home.launchpad {
        return;
    }
    if !shown {
        home.hide_status_tab();
        return;
    }
    if let Some(tab) = &mut home.status_tab {
        tab.shown = true;
        return;
    }
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    home.status_tab = Some(StatusTab::new());
    if me.is_some() {
        home.configure(client, &mut pages.next, &env.limits, out);
    }
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
    pages.shown = pages.shown.checked_add(1).expect("pages shown count fits");
}

/// Open Config's dial watch on its first frame, and keep it with Home.
pub fn config(pages: &mut Pages, limits: &Limits, out: &mut Queue<Request>) {
    let Some(home) = &mut pages.home else { return };
    if !home.launchpad || home.dial.is_some() {
        return;
    }
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    home.dial = super::how::DialWatch::open(&mut pages.next, limits.forge, out);
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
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

    /// The one live delegate of a Chats row's chat, once its read answers
    /// (temper/docs/design/client/tui/pages/waiting.md, 3, *On the launchpad*).
    #[must_use]
    pub fn lone_delegate<'a>(&'a self, client: &'a Client, chat: u64) -> Option<&'a c::TaskLine> {
        let reads = self.home.as_ref()?.lone_delegates.as_ref()?;
        let document = client.document(*reads.watches.get(&chat)?)?;
        if document.state == jig_client::State::Ended || document.too_large.is_some() {
            return None;
        }
        let Latest::Jig(c::Delivery::Tasks(tasks)) = document.latest? else { return None };
        tasks.rows.get(0)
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

pub(super) fn close_answer(pages: &mut Pages, told: &Told, limits: crate::limits::KeptChats) -> bool {
    if let Told::Answered { key, outcome } = told
        && let Some(RowClose::Sent { key: sent }) = &pages.row_close
        && key == sent
    {
        if let Some(open) = &pages.confirm
            && open.sent == Some(*key)
        {
            if limits.ahead != 0
                && super::seen_answered(outcome)
                && let Address::Home { project } = pages.address
                && let c::ObjectKey::Task(task) = open.object
            {
                pages.kept_chats.closed(task, project);
            }
            pages.confirm = None;
        }
        pages.row_close = Some(RowClose::Answered { outcome: outcome.clone() });
        return true;
    }
    false
}
