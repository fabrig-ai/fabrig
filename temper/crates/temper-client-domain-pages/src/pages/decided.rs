//! Decided for you: the open page's projects' decisions (temper/docs/design/client/pages/home-decisions.md, 1).
use super::Pages;
use super::needs::Toasted;
use crate::address::{Filter, InboxDetail};
use crate::pages::{Root, Routing};
use crate::{Address, Limits, forge, owner::Owner};
use alloc::boxed::Box;
use jig_client::{Client, Handle, Key, Latest, Readout, Told, contract as c};
use skein_lib::{Env, List, Queue, Wall};
use temper_client_protocol_wire::v1 as w;

pub const DECIDED_PROJECTS: usize = 4;
pub const DECIDED_SHOWN: usize = 7;
pub(super) const DAY: u64 = 86_400_000_000_000;
pub(super) const WITH_LAUNCHPAD: u32 = 5; // Four foreground projects and one kept launchpad.

fn expiry(at: u64) -> Wall {
    Wall::from_nanos(at.saturating_add(DAY))
}

pub(super) fn showing_until(at: u64, wall: Wall) -> Option<Wall> {
    if wall.as_nanos().saturating_sub(at) < DAY { Some(expiry(at)) } else { None }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub showing: u32,
    pub more: bool,
    pub rows: Box<[DecisionLine]>,
    pub expires: Wall,
}
#[derive(Debug, PartialEq, Eq)]
pub struct DecisionLine {
    pub project: u32,
    pub number: u32,
    pub task: u64,
    pub goal: Option<u64>,
    pub goal_title: Option<Box<[u8]>>,
    pub title: Option<Box<[u8]>>,
    pub milestone: Option<Box<[u8]>>,
    pub at: Wall,
    pub question: Box<[u8]>,
    pub took: Box<[u8]>,
    pub why: Box<[u8]>,
    pub overturned: bool,
    pub state: DecisionTask,
    pub chat_answer: bool,
    pub reach: Option<temper_protocol_reaches::Reach>,
}
impl DecisionLine {
    #[must_use]
    pub fn can_overturn(&self) -> bool {
        !self.overturned && (self.state == DecisionTask::Live || self.chat_answer)
    }

    #[must_use]
    pub fn expires_at(&self) -> Wall {
        expiry(self.at.as_nanos())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionTask {
    Unknown,
    Live,
    Done(Wall),
    Ended(Wall),
}
/// A project's `decided` document as the open page holds it.
#[derive(Clone, Copy, Debug)]
pub enum Document<'a> {
    Unwatched,
    Unknown,
    Ended,
    Delivered(&'a w::Decisions),
    TooLarge(jig_client::TooLarge),
}
#[derive(Debug)]
struct Watched {
    project: u32,
    handle: Option<Handle>,
    document: Option<Box<w::Decisions>>,
    too_large: Option<jig_client::TooLarge>,
}
#[derive(Debug)]
pub(super) struct Store {
    projects: List<Watched>,
    background: Option<u32>,
    more: bool,
    returning: Option<(Filter, Option<u32>, u32)>,
}
impl Store {
    pub(super) fn new() -> Self {
        Self { projects: List::with_capacity(WITH_LAUNCHPAD), background: None, more: false, returning: None }
    }
    pub(super) fn told(
        &mut self,
        told: &Told,
        client: &Client,
        limits: forge::Limits,
        out: &mut Queue<super::Request>,
    ) -> bool {
        for project in self.projects.iter_mut() {
            match told {
                Told::Changed { handle } if project.handle == Some(*handle) => {
                    let document = client.document(*handle);
                    project.too_large = match &document {
                        Some(document) => document.too_large,
                        None => None,
                    };
                    if project.too_large.is_some() {
                        return true;
                    }
                    project.document = match document {
                        Some(document) if document.state != jig_client::State::Ended => match document.latest {
                            Some(Latest::Family(record)) => match forge::decided::document(record, limits) {
                                Some(document) if document.project == project.project => Some(Box::new(document)),
                                Some(_) | None => None,
                            },
                            Some(Latest::Jig(_)) | None => None,
                        },
                        Some(_) | None => None,
                    };
                    return true;
                }
                Told::Ended { handle, .. } if project.handle == Some(*handle) => {
                    project.handle = None;
                    project.document = None;
                    project.too_large = None;
                    out.push(super::Request::Client(jig_client::Event::Unwatch { handle: *handle }));
                    return true;
                }
                Told::Changed { .. }
                | Told::Ended { .. }
                | Told::Link { .. }
                | Told::Pending { .. }
                | Told::Answered { .. }
                | Told::Kept { .. }
                | Told::Dropped { .. }
                | Told::Text { .. }
                | Told::Page { .. } => {}
            }
        }
        false
    }
}

// The inbox's task reader also accepts the archived form of a task document.
pub(super) fn task_read(page: &Readout, task: u64) -> Option<(&c::Task, Option<Wall>)> {
    match page {
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Task(document))) if document.chip.task == task => {
            Some((document, None))
        }
        Readout::Jig(c::ReadResult::Value(c::ReadValue::Ended(ended))) if ended.matches(c::ObjectKey::Task(task)) => {
            match &ended.value {
                c::EndedValue::Task { document, .. } => Some((document, ended.at)),
                c::EndedValue::Proposal(_)
                | c::EndedValue::PersonProposal { .. }
                | c::EndedValue::Escalation { .. }
                | c::EndedValue::Question { .. }
                | c::EndedValue::PersonTask { .. } => None,
            }
        }
        Readout::Jig(_) | Readout::Family { .. } | Readout::Limit | Readout::NotServed { .. } => None,
    }
}

impl Pages {
    /// Refusals from the watched projects that contribute to Decided.
    #[must_use]
    pub fn decided_too_large(&self, project: Option<u32>) -> Box<[jig_client::TooLarge]> {
        let mut refusals = List::with_capacity(self.decided.projects.len());
        for held in &self.decided.projects {
            if self.decided.background != Some(held.project)
                && (project.is_none() || project == Some(held.project))
                && let Some(refused) = held.too_large
            {
                refusals.push(refused).expect("one refusal per watched project");
            }
        }
        refusals.into_boxed()
    }

    /// The rows showing at the wall, of one project or, with `None`, of every watched one, the session's marks applied.
    #[must_use]
    pub fn decided(&self, project: Option<u32>, wall: Wall) -> Option<Shown> {
        let mut showing = 0_u32;
        let mut expires = Wall::from_nanos(u64::MAX);
        let mut more = project.is_none() && self.decided.more;
        for held in &self.decided.projects {
            if let Some(project) = project
                && project != held.project
            {
                continue;
            }
            if self.decided.background == Some(held.project) || held.too_large.is_some() {
                continue;
            }
            let Some(document) = &held.document else { continue };
            more |= document.cut;
            for row in &document.rows {
                if let Some(until) = showing_until(row.at, wall) {
                    showing = showing.checked_add(1).expect("four bounded documents");
                    expires = expires.min(until);
                }
            }
        }
        if showing == 0 {
            return None;
        }
        let mut rows = List::with_capacity(u32::try_from(DECIDED_SHOWN).expect("decision bound fits"));
        let mut before = None;
        // Select the newest seven across four bounded documents, then draw oldest first.
        for _index in 0..DECIDED_SHOWN {
            let mut newest: Option<(u32, &w::Decision)> = None;
            for held in &self.decided.projects {
                if let Some(project) = project
                    && project != held.project
                {
                    continue;
                }
                if self.decided.background == Some(held.project) || held.too_large.is_some() {
                    continue;
                }
                let Some(document) = &held.document else { continue };
                for row in &document.rows {
                    let key = (row.at, held.project, row.number);
                    if showing_until(row.at, wall).is_none() {
                        continue;
                    }
                    if let Some(before) = before
                        && key >= before
                    {
                        continue;
                    }
                    let later = match newest {
                        Some((project, held)) => key > (held.at, project, held.number),
                        None => true,
                    };
                    if later {
                        newest = Some((held.project, row));
                    }
                }
            }
            let Some((project, row)) = newest else { break };
            before = Some((row.at, project, row.number));
            rows.push(self.decision_line(project, row)).expect("seven shown decisions");
        }
        let mut rows = rows.into_boxed();
        rows.reverse();
        Some(Shown { showing, more, rows, expires })
    }
    fn decision_line(&self, project: u32, row: &w::Decision) -> DecisionLine {
        let (title, milestone, state) = match &row.facts {
            Some(facts) => {
                let milestone = match &facts.milestone {
                    Some(milestone) => Some(milestone.title.clone()),
                    None => None,
                };
                let state = match &facts.ended {
                    Some(ended) if ended.done => DecisionTask::Done(Wall::from_nanos(ended.at)),
                    Some(ended) => DecisionTask::Ended(Wall::from_nanos(ended.at)),
                    None => DecisionTask::Live,
                };
                (Some(facts.title.clone()), milestone, state)
            }
            None => (None, None, DecisionTask::Unknown),
        };
        DecisionLine {
            project,
            number: row.number,
            task: row.task,
            goal: row.goal,
            goal_title: row.goal_title.clone(),
            title,
            milestone,
            state,
            chat_answer: row.answered.is_some(),
            at: Wall::from_nanos(row.at),
            question: row.question.clone(),
            took: row.took.clone(),
            why: row.why.clone(),
            overturned: row.overturned || self.overturns.marked(project, row.number),
            reach: temper_protocol_reaches::reach_from(&row.reach),
        }
    }

    /// An addressed decision is not limited to the seven list rows.
    #[must_use]
    pub fn decision_at(&self, filter: Filter, project: Option<u32>, number: u32, wall: Wall) -> Option<DecisionLine> {
        if let Selection::Found(project, row) = self.selection(filter, project, number, wall) {
            Some(self.decision_line(project, row))
        } else {
            None
        }
    }

    #[must_use]
    #[expect(clippy::match_like_matches_macro, reason = "the step subset does not use matches!")]
    pub fn decision_waiting(&self, filter: Filter, project: Option<u32>, number: u32, wall: Wall) -> bool {
        if let Selection::Waiting = self.selection(filter, project, number, wall) { true } else { false }
    }

    fn selection(&self, filter: Filter, project: Option<u32>, number: u32, wall: Wall) -> Selection<'_> {
        if let (Some(filtered), Some(explicit)) = (filter.project, project)
            && filtered != explicit
        {
            return Selection::Absent;
        }
        if let Some(project) = filter.project.or(project) {
            return match self.decisions(project) {
                Document::Delivered(document) => match numbered(document, number) {
                    Some(row) if showing_until(row.at, wall).is_some() => Selection::Found(project, row),
                    None if document.cut => Selection::Unavailable,
                    Some(_) | None => Selection::Absent,
                },
                Document::Unknown | Document::Unwatched => Selection::Waiting,
                Document::Ended | Document::TooLarge(_) => Selection::Unavailable,
            };
        }

        // The bare number is only a key if it is unique across every authorized document.
        let mut found = None;
        let mut waiting = false;
        let mut partial = self.decided.more;
        for held in &self.decided.projects {
            if self.decided.background == Some(held.project) {
                continue;
            }
            match self.decisions(held.project) {
                Document::Delivered(document) => {
                    partial |= document.cut;
                    if let Some(row) = numbered(document, number)
                        && showing_until(row.at, wall).is_some()
                    {
                        if found.is_some() {
                            return Selection::Absent;
                        }
                        found = Some((held.project, row));
                    }
                }
                Document::Unknown | Document::Unwatched => waiting = true,
                Document::Ended | Document::TooLarge(_) => partial = true,
            }
        }
        if waiting {
            Selection::Waiting
        } else if partial {
            Selection::Unavailable
        } else if let Some((project, row)) = found {
            Selection::Found(project, row)
        } else {
            Selection::Absent
        }
    }

    /// A project's document, for a need's reason (`needs-why`).
    #[must_use]
    pub fn decisions(&self, project: u32) -> Document<'_> {
        if self.decided.background == Some(project) {
            return Document::Unwatched;
        }
        for held in &self.decided.projects {
            if held.project != project {
                continue;
            }
            if let Some(refused) = held.too_large {
                return Document::TooLarge(refused);
            }
            return match (&held.document, held.handle) {
                (Some(document), _) => Document::Delivered(document),
                (None, Some(_)) => Document::Unknown,
                (None, None) => Document::Ended,
            };
        }
        Document::Unwatched
    }
}
enum Selection<'a> {
    Found(u32, &'a w::Decision),
    Waiting,
    Unavailable,
    Absent,
}

#[expect(clippy::manual_find, reason = "the step subset does not use closures")]
fn numbered(document: &w::Decisions, number: u32) -> Option<&w::Decision> {
    for row in &document.rows {
        if row.number == number {
            return Some(row);
        }
    }
    None
}

// Findings use the ordinary page's projects; opening a decision only changes its own watches.
pub(super) fn wanted(root: &dyn Root) -> List<u32> {
    watch_projects(root, false)
}

fn watch_projects(root: &dyn Root, decisions: bool) -> List<u32> {
    let pages = root.pages();
    let mut wanted = List::with_capacity(WITH_LAUNCHPAD);
    if !pages.watching || pages.root_pending() || (pages.launchpad && super::launchpad::start_address(&pages.address)) {
        return wanted;
    }
    match pages.address {
        Address::Home { project } => {
            // Decisions and findings join Home's lists after the hello confirms the party.
            if pages.me(root.client()).is_none() {
                return wanted;
            }
            wanted.push(project).expect("one Home project");
        }
        Address::Talk { project, .. } | Address::Tell { project } => {
            wanted.push(project).expect("one Talk or Tell project");
        }
        Address::InboxDetail { filter, detail: InboxDetail::Decided { project, .. } } if decisions => {
            if let Some(me) = pages.me(root.client()) {
                if let Some(project) = filter.project.or(project)
                    && member(me, project)
                {
                    wanted.push(project).expect("the addressed project first");
                }
                if filter.project.is_none() {
                    add_projects(&mut wanted, me);
                }
            }
        }
        Address::AllHome | Address::Inbox { .. } | Address::InboxDetail { .. } => {
            let project = if let Some(filter) = pages.address.inbox_filter() { filter.project } else { None };
            if let Some(project) = project {
                wanted.push(project).expect("one filtered project");
            } else {
                if let Some(inbox) = &pages.inbox {
                    let project = match pages.needs.shown(inbox, root.forge().approvals()) {
                        Some(need) => need.project(),
                        None => None,
                    };
                    if let Some(project) = project {
                        wanted.push(project).expect("shown need first");
                    }
                }
                if let Some(me) = pages.me(root.client()) {
                    add_projects(&mut wanted, me);
                }
            }
        }
        Address::Tasks { project, task: Some(_), .. } if decisions => {
            if let Some(detail) = pages.task_detail()
                && detail.state() == super::task_detail::State::Live
                && let Some(task) = detail.task()
                && crate::question::task_in_words(task)
                && super::needs::task_waits_on_reader(root, task)
            {
                wanted.push(project).expect("one question project");
            }
        }
        Address::NewChat
        | Address::Team { .. }
        | Address::Chats { .. }
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::ConnectModel { .. }
        | Address::Welcome { .. }
        | Address::Chat { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Settings { .. }
        | Address::Repositories { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::Ask { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Adopt { .. } => {}
    }
    wanted
}
fn member(me: &c::Me, project: u32) -> bool {
    for row in &me.projects {
        if row.project == project {
            return true;
        }
    }
    false
}

fn add_projects(wanted: &mut List<u32>, me: &c::Me) {
    for row in &me.projects {
        if usize::try_from(wanted.len()).expect("four projects") == DECIDED_PROJECTS {
            break;
        }
        if !wanted.as_slice().contains(&row.project) {
            wanted.push(row.project).expect("four projects");
        }
    }
}

fn return_address(pages: &mut Pages, client: &Client, wall: Wall) -> Option<Address> {
    let Address::InboxDetail { filter, detail: InboxDetail::Decided { project, number } } = pages.address else {
        pages.decided.returning = None;
        return None;
    };
    let key = (filter, project, number);
    if pages.decided.returning == Some(key) {
        return None;
    }
    pages.decided.returning = None;
    if !pages.watching {
        return None;
    }
    let me = pages.me(client)?;
    if let Some(project) = filter.project.or(project)
        && !member(me, project)
    {
        pages.decided.returning = Some(key);
        return Some(Address::Inbox { filter });
    }
    if let Selection::Absent = pages.selection(filter, project, number, wall) {
        pages.decided.returning = Some(key);
        Some(Address::Inbox { filter })
    } else {
        None
    }
}

pub(super) fn fire(pages: &mut Pages, client: &Client, wall: Wall, out: &mut Queue<super::Request>) {
    if let Some(address) = return_address(pages, client, wall) {
        out.push(super::Request::Replace { address });
    }
}

/// The foreground's bound does not count the one kept launchpad.
pub(super) fn keep_launchpad(wanted: &mut List<u32>, pages: &Pages) -> Option<u32> {
    if let Some(project) = pages.kept_project()
        && !wanted.as_slice().contains(&project)
    {
        wanted.push(project).expect("one kept launchpad");
        Some(project)
    } else {
        None
    }
}

pub(super) fn leave(store: &Store, out: &mut Queue<super::Request>) {
    for row in &store.projects {
        if let Some(handle) = row.handle {
            out.push(super::Request::Client(jig_client::Event::Unwatch { handle }));
        }
    }
}

/// Keep the watches for projects on the open page and on the kept launchpad.
pub fn reconcile(root: &mut dyn Routing, env: &Env<Limits>) {
    let mut wanted = watch_projects(&*root, true);
    let more = match root.pages().me(root.client()) {
        Some(me) => me.projects.len() > wanted.len(),
        None => false,
    };
    let background = keep_launchpad(&mut wanted, root.pages());
    let pages = root.pages_mut();
    if let Some(inbox) = &pages.inbox {
        pages.next = pages.next.max(inbox.next);
    }
    let mut requests = Queue::uncapped();
    let mut kept = List::with_capacity(WITH_LAUNCHPAD);
    for held in core::mem::replace(&mut pages.decided.projects, List::with_capacity(WITH_LAUNCHPAD)).into_boxed() {
        if wanted.as_slice().contains(&held.project) {
            kept.push(held).expect("page projects and launchpad fit");
        } else if let Some(handle) = held.handle {
            requests.push(jig_client::Event::Unwatch { handle });
        }
    }
    for project in wanted.into_boxed() {
        let mut present = false;
        for held in &kept {
            present |= held.project == project;
        }
        if present {
            continue;
        }
        let handle = if let Some(subject) = forge::decided::watch(project, &env.limits.forge) {
            let handle = Handle { asker: Owner::Pages.asker(), number: pages.next };
            pages.next = pages.next.checked_add(1).expect("page handles fit");
            requests.push(jig_client::Event::Watch { handle, subject });
            Some(handle)
        } else {
            None
        };
        kept.push(Watched { project, handle, document: None, too_large: None })
            .expect("page projects and launchpad fit");
    }
    pages.decided.projects = kept;
    pages.decided.background = background;
    pages.decided.more = more;
    if let Some(inbox) = &mut pages.inbox {
        inbox.next = pages.next;
    }
    let address = {
        let parts = root.parts();
        return_address(parts.pages, parts.client, env.wall)
    };
    if let Some(address) = address {
        root.request(env, super::Request::Replace { address });
    }
    for _index in 0..requests.len() {
        let event = requests.pop().expect("bounded reconciliation queue");
        root.request(env, super::Request::Client(event));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Overturn { project: u32, number: u32 },
    Limits { project: u32 },
}
/// Session ownership keeps the message alive across page navigation (client/pages/README.md, Overturn).
#[derive(Debug)]
pub(super) struct Overturns {
    pending: Option<Overturn>,
    marked: List<(u32, u32)>,
}
#[derive(Debug)]
struct Overturn {
    key: Key,
    project: u32,
    number: u32,
    task: u64,
    words: Option<Box<[u8]>>,
}
impl Overturns {
    pub(super) fn new() -> Self {
        Self { pending: None, marked: List::uncapped() }
    }
    pub(super) fn marked(&self, project: u32, number: u32) -> bool {
        self.marked.as_slice().contains(&(project, number))
    }
}
impl Pages {
    #[must_use]
    pub const fn overturn_busy(&self) -> bool {
        self.overturns.pending.is_some()
    }
    /// A focus request held for this visit to the project's How work runs.
    #[must_use]
    pub fn reaches_focus(&self, project: u32) -> Option<u64> {
        if self.reaches_focus_for == Some(project) { Some(self.reaches_focus_count) } else { None }
    }
}

pub fn act(root: &mut dyn Routing, env: &Env<Limits>, act: Act) {
    match act {
        Act::Overturn { project, number } => overturn(root, env, project, number),
        Act::Limits { project } => {
            let pages = root.pages_mut();
            pages.reaches_focus_count = pages.reaches_focus_count.checked_add(1).expect("focus count fits");
            pages.reaches_focus_for = Some(project);
            root.request(env, super::Request::Show { address: Address::Settings { project } });
        }
    }
}

fn overturn(root: &mut dyn Routing, env: &Env<Limits>, project: u32, number: u32) {
    if root.pages().overturn_busy() {
        return;
    }
    if let Address::InboxDetail { filter, detail: InboxDetail::Decided { project: in_project, number: open } } =
        root.pages().address
    {
        if open == number
            && let Some(row) = root.pages().decision_at(filter, in_project, open, env.wall)
            && row.project == project
            && row.can_overturn()
        {
            send_overturn(root, env, &row);
        }
        return;
    }
    let shown = match root.pages().address {
        Address::Home { project: home } if home == project => super::home::facts(&*root, project, env.wall).decided,
        Address::AllHome => root.pages().decided(None, env.wall),
        Address::Inbox { filter } | Address::InboxDetail { filter, .. }
            if filter.project.is_none() || filter.project == Some(project) =>
        {
            root.pages().decided(filter.project, env.wall)
        }
        Address::Home { .. }
        | Address::Inbox { .. }
        | Address::InboxDetail { .. }
        | Address::Team { .. }
        | Address::NewChat
        | Address::Chats { .. }
        | Address::Accounts
        | Address::Forges
        | Address::ConnectForge { .. }
        | Address::ConnectModel { .. }
        | Address::Welcome { .. }
        | Address::Chat { .. }
        | Address::Talk { .. }
        | Address::Task { .. }
        | Address::Work { .. }
        | Address::WorkOverview { .. }
        | Address::Changes { .. }
        | Address::Settings { .. }
        | Address::Repositories { .. }
        | Address::Models { .. }
        | Address::Builders { .. }
        | Address::Role { .. }
        | Address::Rule { .. }
        | Address::Goals { .. }
        | Address::Waits { .. }
        | Address::Tasks { .. }
        | Address::Ask { .. }
        | Address::Told
        | Address::Remembered
        | Address::Members
        | Address::Limits
        | Address::Tell { .. }
        | Address::Adopt { .. } => None,
    };
    let Some(form) = shown else { return };
    for row in form.rows {
        if row.project == project && row.number == number && row.can_overturn() {
            send_overturn(root, env, &row);
            return;
        }
    }
}
fn send_overturn(root: &mut dyn Routing, env: &Env<Limits>, row: &DecisionLine) {
    let project = row.project;
    let number = row.number;
    let Some(wire_row) = overturn_row(root.pages(), project, number) else { return };
    let task = forge::decided::overturn_target(wire_row);
    let words = forge::decided::overturn_words(wire_row);
    let Some(request) = forge::decided::overturn(project, number, &env.limits.forge) else { return };
    if jig_client::contract::Text::new(words.clone(), env.limits.client.domain.text).is_err() {
        return;
    }
    root.pages_mut().serial = root.pages().serial.checked_add(1).expect("page keys fit");
    let key = Key { asker: Owner::Pages.asker(), number: root.pages().serial };
    root.pages_mut().overturns.pending = Some(Overturn { key, project, number, task, words: Some(words) });
    root.pages_mut().shown = root.pages().shown.checked_add(1).expect("pages shown fits");
    root.request(env, crate::pages::Request::Client(jig_client::Event::Send { key, name: None, request }));
}
fn overturn_row(pages: &Pages, project: u32, number: u32) -> Option<&w::Decision> {
    if let Document::Delivered(document) = pages.decisions(project) {
        for row in &document.rows {
            if row.number == number {
                return Some(row);
            }
        }
    }
    None
}

pub(super) fn overturn_told(
    pages: &mut Pages,
    env: &Env<Limits>,
    client: &Client,
    told: &Told,
    out: &mut Queue<super::Request>,
) -> bool {
    let Some(pending) = &pages.overturns.pending else { return false };
    let outcome = match told {
        Told::Answered { key, outcome } if *key == pending.key => outcome,
        Told::Pending { key } if *key == pending.key => {
            if let Some(request) = client.pending(*key)
                && request.progress == jig_client::Progress::Unknown
            {
                &jig_client::Outcome::Unknown
            } else {
                return true;
            }
        }
        Told::Answered { .. }
        | Told::Pending { .. }
        | Told::Changed { .. }
        | Told::Ended { .. }
        | Told::Link { .. }
        | Told::Kept { .. }
        | Told::Dropped { .. }
        | Told::Page { .. }
        | Told::Text { .. } => return false,
    };
    let mut pending = pages.overturns.pending.take().expect("matched overturn");
    let toast = if let Some(words) = pending.words.take() {
        if forge::decided::overturned(outcome, env.limits.forge) {
            pages.overturns.marked.push((pending.project, pending.number)).expect("session marks grow");
            pages.serial = pages.serial.checked_add(1).expect("page keys fit");
            pending.key = Key { asker: Owner::Pages.asker(), number: pages.serial };
            let request = jig_client::Ask::Jig(Box::new(jig_client::contract::Ask::Message {
                project: pending.project,
                task: pending.task,
                words: jig_client::contract::Text::new(words, env.limits.client.domain.text)
                    .expect("overturn words bounded at act"),
            }));
            out.push(super::Request::Client(jig_client::Event::Send { key: pending.key, name: None, request }));
            pages.overturns.pending = Some(pending);
            return true;
        }
        Toasted::OverturnAlready
    } else {
        match outcome {
            jig_client::Outcome::Answered(jig_client::Answered::Jig(jig_client::contract::Answer::Done(_))) => {
                Toasted::Overturned
            }
            jig_client::Outcome::Answered(_)
            | jig_client::Outcome::Unknown
            | jig_client::Outcome::NotKept
            | jig_client::Outcome::Limit
            | jig_client::Outcome::Unconfirmed
            | jig_client::Outcome::Held
            | jig_client::Outcome::Unsent
            | jig_client::Outcome::Full { .. }
            | jig_client::Outcome::Lost => Toasted::OverturnEnded,
        }
    };
    pages.needs.say(toast, env.now);
    true
}
